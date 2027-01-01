//! An AI server that says what the test wants, and receipts to give it.
#![allow(dead_code)]

use chrono::{NaiveDate, NaiveTime};
use groschen_link::ai::AiServer;
use groschen_model::format::{amount, rate};
use groschen_model::rules::{self, Found};
use groschen_model::{FileRef, Lists, Payment, Receipt, Trip, file_id, new_id};
use groschen_reading::{Context, Files, Problem, read};
use groschen_samples::{Sample, truth};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub struct Asked {
    pub body: Value,
    /// "receipt", "lines", "about" or "dictated", by the schema.
    pub task: String,
    /// How often this task was asked before.
    pub nth: usize,
}

impl Asked {
    pub fn prompt(&self) -> String {
        match &self.body["messages"][1]["content"] {
            Value::String(s) => s.clone(),
            parts => parts.as_array().unwrap().iter().filter_map(|p| p["text"].as_str()).collect(),
        }
    }
    pub fn pictures(&self) -> usize {
        self.body["messages"][1]["content"].as_array().map_or(0, |a| a.iter().filter(|p| p["type"] == "image_url").count())
    }
    pub fn format(&self) -> &str {
        self.body["response_format"]["type"].as_str().unwrap_or("")
    }
}

pub enum Say {
    Json(Value),
    Text(String),
    Status(u16, String),
    /// Takes longer than anybody waits: closes without an answer.
    Gone,
}

pub struct Fake {
    pub server: AiServer,
    pub asked: Arc<Mutex<Vec<Asked>>>,
}

impl Fake {
    pub async fn new(script: impl Fn(&Asked) -> Say + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let asked: Arc<Mutex<Vec<Asked>>> = Default::default();
        let (script, log) = (Arc::new(script), asked.clone());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let (script, log) = (script.clone(), log.clone());
                tokio::spawn(async move {
                    let mut buf = vec![];
                    loop {
                        let head = loop {
                            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                break i + 4;
                            }
                            if s.read_buf(&mut buf).await.unwrap_or(0) == 0 {
                                return;
                            }
                        };
                        let h = String::from_utf8_lossy(&buf[..head]).to_lowercase();
                        let len: usize = h.lines().find_map(|l| l.strip_prefix("content-length:")).map_or(0, |v| v.trim().parse().unwrap());
                        while buf.len() < head + len {
                            if s.read_buf(&mut buf).await.unwrap_or(0) == 0 {
                                return;
                            }
                        }
                        let (status, body) = if h.starts_with("get") {
                            (200, json!({ "data": [{ "id": "test-model" }] }).to_string())
                        } else {
                            let body: Value = serde_json::from_slice(&buf[head..head + len]).unwrap();
                            let all = body.to_string();
                            let task = ["lines", "about", "dictated"].into_iter().find(|t| all.contains(&format!("groschen_{t}"))).unwrap_or(if all.contains("Du schreibst Belege ab") { "lines" } else { "receipt" });
                            let say = {
                                let mut log = log.lock().unwrap();
                                let nth = log.iter().filter(|a| a.task == task).count();
                                log.push(Asked { body, task: task.into(), nth });
                                script(log.last().unwrap())
                            };
                            let wrap = |t: String| (200, json!({ "model": "test-model", "choices": [{ "message": { "content": t } }] }).to_string());
                            match say {
                                Say::Json(v) => wrap(v.to_string()),
                                Say::Text(t) => wrap(t),
                                Say::Status(s, t) => (s, json!({ "error": { "message": t } }).to_string()),
                                Say::Gone => return,
                            }
                        };
                        buf.drain(..head + len);
                        let out = format!("HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                        if s.write_all(out.as_bytes()).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        Self { server: AiServer { base_url, ..Default::default() }, asked }
    }

    pub fn tasks(&self) -> Vec<String> {
        self.asked.lock().unwrap().iter().map(|a| a.task.clone()).collect()
    }
}

#[derive(Default)]
pub struct Disk(pub HashMap<String, Vec<u8>>);

impl Files for Disk {
    fn load(&self, id: &str) -> Option<Vec<u8>> {
        self.0.get(id).cloned()
    }
}

impl Disk {
    pub fn put(&mut self, name: &str, kind: &str, data: &[u8]) -> FileRef {
        let id = file_id(data);
        self.0.insert(id.clone(), data.to_vec());
        FileRef { id, name: name.into(), kind: kind.into(), size: data.len() as u64, ..Default::default() }
    }
}

pub fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// The trip that fits the samples, a day later.
pub fn ctx() -> Context {
    let at = |d| date(2027, 1, d).and_time(NaiveTime::MIN);
    let trip = Trip { id: new_id(), title: "Messe Musterhafen".into(), place: "Musterhafen".into(), start: at(12), end: at(15), ..Default::default() };
    let rates = groschen_reading::rates::parse(r#"<a><Cube time="2027-01-20"><Cube currency="CHF" rate="0.9412"/></Cube></a>"#).unwrap();
    Context { lists: Lists::preset(), trips: vec![trip], person: "Anna Beispiel".into(), today: date(2027, 1, 21), rates, ..Default::default() }
}

pub fn receipt(file: FileRef) -> Receipt {
    Receipt { id: new_id(), person: new_id(), created: 1_800_500_000, files: vec![file], ..Default::default() }
}

/// A sample as a device sends it, with the text it has recognised or without.
pub fn handed_in(s: &Sample, with_text: bool) -> (Receipt, Disk) {
    let mut disk = Disk::default();
    let mut f = disk.put(&format!("{}.jpg", s.name), "image/jpeg", s.picture);
    if with_text {
        f.text = groschen_samples::text(s);
    }
    (receipt(f), disk)
}

/// What a good model answers to a sample.
pub fn good(name: &str) -> Value {
    let f = truth(name);
    let cur = if f.currency.is_empty() { "EUR" } else { &f.currency };
    let m = |v| amount(v, cur);
    json!({
        "merchant": f.merchant, "number": f.number, "date_text": "", "date": f.date.unwrap().to_string(), "gross_text": "", "gross": m(f.gross.unwrap()),
        "currency_text": cur, "currency": cur, "taxes_text": "",
        "taxes": f.taxes.iter().map(|t| json!({ "rate": rate(t.rate), "net": m(t.net), "tax": m(t.tax) })).collect::<Vec<_>>(),
        "tip": f.tip.map(m).unwrap_or_default(),
        "payment": match f.payment { Payment::Cash => "bar", Payment::Private => "karte", Payment::CompanyCard => "firmenkarte", Payment::Invoice => "rechnung", Payment::Unknown => "" },
        "recipient": "", "tax_number": "", "what": f.what, "occasion": "", "guests": "", "project": "", "category": "", "trip": "", "unsure": [], "several": false
    })
}

/// The lines with numbers, as a model copies them.
pub fn copied(text: &str) -> Value {
    json!({ "lines": text.lines().filter(|l| l.contains(|c: char| c.is_ascii_digit())).collect::<Vec<_>>() })
}

pub async fn run(r: &Receipt, disk: &Disk, ctx: &Context, fake: &Fake) -> Result<(Receipt, Found), Problem> {
    let found = tokio::time::timeout(Duration::from_secs(60), read(r, disk, ctx, Some(&fake.server))).await.expect("took too long")?;
    Ok((rules::take(r, &found, 1, &ctx.lists).0, found))
}
