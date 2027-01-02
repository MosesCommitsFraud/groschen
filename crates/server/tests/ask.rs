//! Questions to the AI: what it gets to see, and who may ask about what.

mod common;

use common::*;
use groschen_client::Client;
use groschen_link::proto::{Admin, DeviceKind, ErrorCode, Job, Turn};
use groschen_model::{Change, Payment};
use groschen_server::reading::Ai;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Answers every question the same and remembers what it was asked. Refuses prompts longer than `most`.
struct Model {
    url: String,
    asked: Arc<Mutex<Vec<String>>>,
    /// The model each question was for.
    used: Arc<Mutex<Vec<String>>>,
}

async fn model(answer: Value, most: usize) -> Model {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let (asked, used) = (Arc::new(Mutex::new(vec![])), Arc::new(Mutex::new(vec![])));
    let (all, names) = (asked.clone(), used.clone());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let (all, names, answer) = (all.clone(), names.clone(), answer.clone());
            tokio::spawn(async move {
                let mut b = vec![];
                let body = loop {
                    if s.read_buf(&mut b).await.unwrap_or(0) == 0 {
                        return;
                    }
                    let Some(at) = b.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                    let head = String::from_utf8_lossy(&b[..at]).to_lowercase();
                    let n: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).map_or(0, |n| n.trim().parse().unwrap());
                    if b.len() >= at + 4 + n {
                        break b[at + 4..at + 4 + n].to_vec();
                    }
                };
                let q: Value = serde_json::from_slice(&body).unwrap();
                let prompt = q["messages"][1]["content"].as_str().unwrap().to_string();
                names.lock().unwrap().push(q["model"].as_str().unwrap().to_string());
                let fits = prompt.len() <= most;
                all.lock().unwrap().push(prompt);
                let (status, out) = if fits { ("200 OK", json!({ "model": "m", "choices": [{ "message": { "content": answer.to_string() } }] })) } else { ("400 Bad Request", json!({ "error": "context length" })) };
                let out = out.to_string();
                s.write_all(format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{out}", out.len()).as_bytes()).await.ok();
            });
        }
    });
    Model { url, asked, used }
}

async fn server(m: &Model) -> TestServer {
    let mut s = TestServer::with(Arc::new(Ai(None))).await;
    s.stop().await;
    s.ai_url = m.url.clone();
    s.start().await;
    s
}

fn spend(c: &Client, what: &str, cents: i64) -> String {
    c.add(vec![], "", vec![Change::What(what.into()), Change::Gross(Some(cents)), Change::Date("2027-01-12".parse().ok()), Change::Payment(Payment::Cash)]).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_asks_about_what_they_may_not_see() {
    let m = model(json!({ "answer": "Das Taxi [[B1]] für 23,50 €, sonst 77,00 €.", "citations": ["B1"] }), usize::MAX).await;
    let s = server(&m).await;
    let (anna, ben) = (s.app("Anna", false).await, s.app("Ben", true).await);
    let taxi = spend(&anna.client, "Taxi", 2350);
    spend(&ben.client, "Geheimes Abendessen", 9900);
    anna.until(|s| s.unsent.is_empty()).await;
    ben.until(|s| s.unsent.is_empty()).await;

    let ask = async |c: &Arc<Client>, all| c.ask_ai("Was war das?".into(), vec![Turn { question: "Vorher?".into(), answer: "Ja [[x]]".into() }], all).await;
    let told = ask(&anna.client, false).await.unwrap();
    assert_eq!(told.text, format!("Das Taxi [[{taxi}]] für 23,50 €, sonst 77,00 €."));
    assert_eq!((told.doubtful, told.left_out), (vec!["77,00 €".to_string()], 0));
    let prompt = m.asked.lock().unwrap().pop().unwrap();
    assert!(prompt.contains("Taxi") && prompt.contains("Frage: Vorher?") && !prompt.contains("Abendessen") && !prompt.contains("Ben"));

    // everybody's: for admins only, and the AI is not even asked
    assert!(ask(&anna.client, true).await.is_err());
    assert!(m.asked.lock().unwrap().is_empty());
    ask(&ben.client, true).await.unwrap();
    let prompt = m.asked.lock().unwrap().pop().unwrap();
    assert!(prompt.contains("Taxi") && prompt.contains("Abendessen") && prompt.contains("von: Anna"));
    // and on a computer only
    let (phone, p, _) = s.waiting("Cem", DeviceKind::Phone).await;
    s.let_in(&p.id, true);
    assert_eq!(phone.ask("?".into(), vec![], true).await.unwrap_err().code(), Some(ErrorCode::NotAllowed));
    // strangers and whoever waits get nothing
    let (waits, _, _) = s.waiting("Dana", DeviceKind::Computer).await;
    assert_eq!(waits.ask("?".into(), vec![], false).await.unwrap_err().code(), Some(ErrorCode::NotLetIn));
    assert!(m.asked.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn questions_go_to_the_model_chosen_for_them() {
    let m = model(json!({ "answer": "Gut.", "citations": [] }), usize::MAX).await;
    let s = server(&m).await;
    let ben = s.app("Ben", true).await;
    for order in [None, Some(Admin::SetModel { model: "liest".into() }), Some(Admin::SetModelFor { job: Job::Ask, model: "klug".into() }), Some(Admin::SetModelFor { job: Job::Ask, model: String::new() })] {
        if let Some(o) = order {
            ben.client.admin(o).await.unwrap();
        }
        ben.client.ask_ai("Was?".into(), vec![], false).await.unwrap();
    }
    assert_eq!(*m.used.lock().unwrap(), ["m", "liest", "klug", "liest"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn who_does_not_want_the_ai_is_left_out() {
    let m = model(json!({ "answer": "Gut.", "citations": [] }), usize::MAX).await;
    let s = server(&m).await;
    let (anna, ben) = (s.app("Anna", false).await, s.app("Ben", true).await);
    spend(&anna.client, "Taxi", 2350);
    anna.until(|s| s.unsent.is_empty()).await;
    anna.client.set_ai(false).await.unwrap();
    assert!(anna.client.ask_ai("Was?".into(), vec![], false).await.unwrap_err().to_string().contains("ausgeschaltet"));
    assert!(m.asked.lock().unwrap().is_empty());
    assert_eq!(ben.client.ask_ai("Was?".into(), vec![], true).await.unwrap().left_out, 1);
    let prompt = m.asked.lock().unwrap().pop().unwrap();
    assert!(!prompt.contains("Taxi") && !prompt.contains("23,50"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_small_model_gets_less_to_read() {
    let m = model(json!({ "answer": "Gut.", "citations": [] }), 14_000).await;
    let s = server(&m).await;
    let anna = s.app("Anna", false).await;
    for i in 0..220 {
        spend(&anna.client, &format!("Fahrt zu einem weit entfernten Kunden Nummer {i}"), 1000 + i);
    }
    anna.until(|s| s.unsent.is_empty()).await;
    assert_eq!(anna.client.ask_ai("Was?".into(), vec![], false).await.unwrap().text, "Gut.");
    // three ways to ask for the format, then once with less
    let sizes: Vec<usize> = m.asked.lock().unwrap().iter().map(String::len).collect();
    assert!(sizes.len() == 4 && sizes[3] < sizes[0] / 2, "{sizes:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_admin_enters_something_for_somebody_else() {
    let s = TestServer::new().await;
    let (anna, ben) = (s.app("Anna", false).await, s.app("Ben", true).await);
    let to = anna.client.state().me.id.clone();
    let mut lists = ben.client.state().lists.clone();
    lists.cost_centers.push(groschen_model::CostCenter { id: "k".into(), number: "1".into(), name: "Vertrieb".into(), retired: false });
    ben.client.admin(groschen_link::proto::Admin::PutLists { lists }).await.unwrap();
    s.store.operator_set(&to, None, Some("k"), None).unwrap();
    ben.until(|s| s.people.iter().any(|p| p.cost_center == "k")).await;
    let id = ben.client.add(vec![picture(1, 3000)], "", vec![Change::Person(to.clone())]).unwrap();
    let r = anna.until(|s| s.receipt(&id).is_some()).await.receipt(&id).unwrap().clone();
    assert_eq!((r.person, r.fields.cost_center.as_str()), (to.clone(), "k"));
    assert!(ben.client.state().receipt(&id).is_none_or(|r| r.fields.cost_center == "k"));
    assert!(s.store.log(&id).unwrap().iter().all(|l| l.who == "Ben"));
    // nobody else can
    assert!(anna.client.add(vec![], "Taxi", vec![Change::Person(ben.client.state().me.id.clone())]).is_err());
}
