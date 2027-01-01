//! The administration page's tools, as the page calls them.

mod common;

use common::*;
use groschen_model::{Access, Change};
use groschen_server::config::Config;
use groschen_server::mcp::{Running, State, Tools};
use serde_json::{Value, json};

struct Page(Tools);

impl Page {
    fn new(s: &TestServer, admin_tools: bool) -> Self {
        Self(Tools { config: Config { admin_tools, ..s.config() }, store: s.store.clone(), running: State::new(Running::Here) })
    }

    async fn ask(&self, method: &str, params: Value) -> Value {
        self.0.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })).await.unwrap()
    }

    async fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        let r = self.ask("tools/call", json!({ "name": name, "arguments": args })).await["result"].clone();
        if r["isError"] == true { Err(r["content"][0]["text"].as_str().unwrap().into()) } else { Ok(r) }
    }

    async fn ok(&self, name: &str, args: Value) -> Value {
        self.call(name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    async fn all(&self) -> Value {
        self.ok("groschen_admin", json!({})).await["structuredContent"].clone()
    }
}

fn id_of(all: &Value, name: &str) -> String {
    all["people"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap_or_else(|| panic!("{name}"))["id"].as_str().unwrap().into()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_manages_everything() {
    let s = TestServer::new().await;
    let p = Page::new(&s, true);
    let a = s.app("Anna", false).await;
    a.client.add(vec![picture(1, 1000)], "", vec![Change::What("Geheimes Abendessen".into())]).unwrap();
    a.until(|s| s.unsent.is_empty()).await;
    let b = s.join("Ben").await;
    let all = p.all().await;
    let (anna, ben) = (id_of(&all, "Anna"), id_of(&all, "Ben"));
    assert!(!all.to_string().contains("Geheimes"), "no receipts here");

    p.ok("accept_person", json!({ "person": ben })).await;
    b.until(|s| s.me.access == Access::Active).await;
    p.ok("change_list", json!({ "list": "cost_centers", "number": "100", "name": "Vertrieb" })).await;
    let all = p.all().await;
    let center = all["lists"]["cost_centers"].as_array().unwrap().iter().find(|c| c["name"] == "Vertrieb").unwrap()["id"].clone();
    p.ok("set_person", json!({ "person": ben, "cost_center": center, "admin": "true" })).await;
    let st = b.until(|s| s.me.admin).await;
    assert_eq!(st.me.cost_center, center.as_str().unwrap());
    p.ok("change_list", json!({ "list": "cost_centers", "id": center, "retired": true })).await;
    assert!(p.all().await["lists"]["cost_centers"].as_array().unwrap().iter().any(|c| c["id"] == center && c["name"] == "Vertrieb" && c["retired"] == true));
    assert!(p.call("change_list", json!({ "list": "projects", "id": "GIBTSNICHT", "name": "x" })).await.is_err());

    p.ok("set_person", json!({ "person": anna, "blocked": true })).await;
    a.until(|s| s.receipts.is_empty()).await;
    p.ok("set_company", json!({ "name": "Beispiel GmbH" })).await;
    assert_eq!(p.all().await["company"], "Beispiel GmbH");

    let old = p.ok("show_company_code", json!({})).await;
    assert_eq!(old["content"][1]["mimeType"], "image/png");
    assert_eq!(p.ok("show_company_code", json!({})).await["structuredContent"]["code"], old["structuredContent"]["code"]);
    assert_ne!(p.ok("renew_company_code", json!({})).await["structuredContent"]["code"], old["structuredContent"]["code"]);

    // someone who was there already, with a new device
    let _c = s.join("Ben neu").await;
    let all = p.all().await;
    p.ok("assign_person", json!({ "waiting": id_of(&all, "Ben neu"), "person": ben })).await;
    let all = p.all().await;
    let devices = all["people"].as_array().unwrap().iter().find(|x| x["id"] == ben.as_str()).unwrap()["devices"].clone();
    assert_eq!(devices.as_array().unwrap().len(), 2);
    p.ok("remove_device", json!({ "device": devices[1]["id"] })).await;
    let _d = s.join("Fremd").await;
    p.ok("reject_person", json!({ "person": id_of(&p.all().await, "Fremd") })).await;
    assert!(!p.all().await.to_string().contains("Fremd"));
}

#[tokio::test(flavor = "multi_thread")]
async fn rates_follow_each_other() {
    let s = TestServer::new().await;
    let p = Page::new(&s, true);
    let of = |r: Value| -> Vec<(String, Value, i64)> {
        r["structuredContent"]["rates"].as_array().unwrap().iter().filter(|r| r["place"] == "XX-TEST").map(|r| (r["from"].as_str().unwrap().into(), r["until"].clone(), r["full"].as_i64().unwrap())).collect()
    };
    let rate = |from: &str, full: Value| json!({ "place": "xx-test", "name": "Testland", "from": from, "until": "", "full": full, "part": 2000, "night": 9000 });
    p.ok("set_rate", rate("2027-01-01", json!(3000))).await;
    p.ok("set_rate", rate("2028-01-01", json!("3200"))).await;
    p.ok("set_rate", rate("2026-01-01", json!(2800))).await;
    let mut l = of(p.ok("list_rates", json!({})).await);
    l.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(l, [("2026-01-01".into(), json!("2026-12-31"), 2800), ("2027-01-01".into(), json!("2027-12-31"), 3000), ("2028-01-01".into(), Value::Null, 3200)]);
    for bad in [json!("viel"), json!(-1), json!(99_999_999)] {
        assert!(p.call("set_rate", rate("2029-01-01", bad)).await.is_err());
    }
    p.ok("remove_rate", json!({ "place": "XX-TEST", "from": "2028-01-01" })).await;
    assert_eq!(of(p.ok("list_rates", json!({})).await).len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_secret_of_the_backup_never_comes_back() {
    let s = TestServer::new().await;
    let p = Page::new(&s, true);
    let set = |url: &str, secret: &str| json!({ "kind": "webdav", "url": url, "user": "anna", "secret": secret });
    assert!(p.call("set_backup", set("nas.example", "ganz-geheim")).await.is_err());
    p.ok("set_backup", set("https://nas.example/dav", "ganz-geheim")).await;
    let all = p.all().await;
    assert_eq!((&all["backup"]["has_secret"], &all["backup"]["user"]), (&json!(true), &json!("anna")));
    let status = p.ok("groschen_status", json!({})).await;
    assert!(!format!("{all}{status}").contains("ganz-geheim"));
    p.ok("set_backup", set("https://nas.example/dav", "")).await;
    assert_eq!(p.all().await["backup"]["has_secret"], true);
    p.ok("remove_backup", json!({})).await;
    assert_eq!(p.all().await["backup"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_sees_two_tools_and_without_the_page_one() {
    let s = TestServer::new().await;
    let p = Page::new(&s, true);
    let tools = p.ask("tools/list", json!({})).await["result"]["tools"].clone();
    let open: Vec<_> = tools.as_array().unwrap().iter().filter(|t| t["_meta"]["ui"]["visibility"] != json!(["app"])).map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(open, ["groschen_status", "groschen_admin"]);
    let uri = json!({ "uri": "ui://groschen/admin" });
    assert!(p.ask("resources/read", uri.clone()).await["result"]["contents"][0]["text"].as_str().unwrap().contains("<title>Groschen</title>"));
    assert_eq!(p.ask("initialize", json!({ "protocolVersion": "2025-06-18" })).await["result"]["protocolVersion"], "2025-06-18");
    assert!(p.ask("gibt/es/nicht", json!({})).await["error"].is_object());
    assert!(p.0.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await.is_none());

    let p = Page::new(&s, false);
    assert_eq!(p.ask("tools/list", json!({})).await["result"]["tools"].as_array().unwrap().len(), 1);
    for t in tools.as_array().unwrap().iter().skip(1) {
        assert!(p.call(t["name"].as_str().unwrap(), json!({})).await.unwrap_err().contains("gibt es nicht"));
    }
    assert!(p.ask("resources/read", uri).await["error"].is_object());
}
