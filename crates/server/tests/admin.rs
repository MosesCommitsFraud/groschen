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
    // the answer comes at once, and so do the rights on the device
    p.ok("set_person", json!({ "person": ben, "name": "Ben B.", "admin": true })).await;
    assert_eq!(b.until(|s| s.me.admin).await.me.name, "Ben B.");
    assert_eq!(p.all().await["people"].as_array().unwrap().iter().find(|x| x["id"] == ben.as_str()).unwrap()["admin"], true);
    p.ok("set_person", json!({ "person": ben, "admin": "false" })).await;
    b.until(|s| !s.me.admin).await;
    assert!(p.call("set_person", json!({ "person": ben, "admin": "vielleicht" })).await.is_err());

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
    // what admins do in the desktop app is not here as well
    assert!(tools.as_array().unwrap().iter().all(|t| !t["title"].as_str().unwrap().is_empty() && !t["name"].as_str().unwrap().contains("rate") && !t["name"].as_str().unwrap().contains("list")));
    // the address changes with the version, so that no platform shows an old page after an update
    let address = tools.as_array().unwrap().iter().find(|t| t["name"] == "groschen_admin").unwrap()["_meta"]["ui"]["resourceUri"].clone();
    assert_eq!(address, concat!("ui://groschen/admin/", env!("CARGO_PKG_VERSION")));
    assert_eq!(p.ask("resources/list", json!({})).await["result"]["resources"][0]["uri"], address);
    let uri = json!({ "uri": address });
    let plain = p.ask("resources/read", json!({ "uri": "ui://groschen/admin" })).await;
    assert_eq!(plain["result"]["contents"][0]["uri"], "ui://groschen/admin");
    let page = p.ask("resources/read", uri.clone()).await["result"]["contents"][0]["text"].as_str().unwrap().to_string();
    assert!(page.contains("<title>Groschen</title>"));
    // the frame of the platform blocks forms without a word: no button in one would do anything
    assert!(!page.contains("h('form'") && !page.contains("onsubmit"));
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
