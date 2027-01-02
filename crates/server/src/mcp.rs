//! The administration page and its tools over MCP (stdio, one JSON message per line). No receipt passes through here.

use crate::backup::{self, Kind, Target};
use crate::config::Config;
use crate::server::{company_ticket, log};
use crate::store::Store;
use anyhow::{Context, Result, bail};
use base64::Engine;
use chrono::NaiveDate;
use groschen_link::ai::AiServer;
use groschen_model::{Access, CostCenter, Item, Rate, new_id};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// The page (MCP Apps): a platform shows it in a frame of its own and passes its tool calls on.
const PAGE: &str = include_str!("admin.html");
const PAGE_URI: &str = "ui://groschen/admin";
const PAGE_TYPE: &str = "text/html;profile=mcp-app";
/// How long the status waits for the AI and the speech model.
const PATIENCE: Duration = Duration::from_secs(6);

/// What this process has to do with answering the devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Running {
    /// Another process does it, or none.
    Elsewhere = 0,
    /// Connects to the relay; takes up to 20 seconds.
    Starting = 1,
    Here = 2,
    /// Only for the command line: nobody answers.
    No = 3,
}

#[derive(Clone)]
pub struct State(Arc<AtomicU8>);

impl State {
    pub fn new(r: Running) -> Self {
        Self(Arc::new(AtomicU8::new(r as u8)))
    }

    pub fn set(&self, r: Running) {
        self.0.store(r as u8, Ordering::Relaxed);
    }

    pub fn is(&self, r: Running) -> bool {
        self.0.load(Ordering::Relaxed) == r as u8
    }

    /// For the page and for people.
    fn words(&self) -> (&'static str, &'static str) {
        match self.0.load(Ordering::Relaxed) {
            1 => ("starting", "startet, in wenigen Sekunden bereit"),
            2 => ("yes", "läuft"),
            3 => ("no", "läuft nicht"),
            _ => ("elsewhere", "läuft in einem anderen Prozess auf demselben Datenordner"),
        }
    }
}

pub struct Tools {
    pub config: Config,
    pub store: Arc<Store>,
    pub running: State,
}

/// A PNG of the code, large enough for a phone camera.
fn qr_png(text: &str) -> Result<Vec<u8>> {
    const PX: usize = 6;
    const EDGE: usize = 4;
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L)?;
    let (n, dark) = (code.width(), code.to_colors());
    let size = (n + 2 * EDGE) * PX;
    let mut img = vec![255u8; size * size];
    for (i, _) in dark.iter().enumerate().filter(|(_, c)| **c == qrcode::Color::Dark) {
        let (x, y) = ((i % n + EDGE) * PX, (i / n + EDGE) * PX);
        for row in y..y + PX {
            img[row * size + x..row * size + x + PX].fill(0);
        }
    }
    let mut out = vec![];
    let mut enc = png::Encoder::new(&mut out, size as u32, size as u32);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header()?;
    w.write_image_data(&img)?;
    w.finish()?;
    Ok(out)
}

/// None when it is not given; given and empty is an answer of its own.
fn text<'a>(args: &'a Value, name: &str) -> Option<&'a str> {
    args.get(name).and_then(Value::as_str).map(str::trim)
}

fn needed<'a>(args: &'a Value, name: &str) -> Result<&'a str> {
    text(args, name).filter(|s| !s.is_empty()).with_context(|| format!("{name} fehlt"))
}

/// Some platforms send every input as text.
fn flag(args: &Value, name: &str) -> Result<Option<bool>> {
    Ok(match args.get(name) {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::String(s)) if matches!(s.as_str(), "true" | "false") => Some(s == "true"),
        Some(Value::String(s)) if s.is_empty() => None,
        Some(v) => bail!("{name} muss true oder false sein, nicht {v}"),
    })
}

fn cents(args: &Value, name: &str) -> Result<i64> {
    let v = args.get(name).with_context(|| format!("{name} fehlt"))?;
    v.as_i64().or_else(|| v.as_str()?.trim().parse().ok()).with_context(|| format!("{name} muss ein Betrag in Cent sein, nicht {v}"))
}

fn day(args: &Value, name: &str) -> Result<Option<NaiveDate>> {
    text(args, name).filter(|s| !s.is_empty()).map(|s| s.parse().with_context(|| format!("{name} muss ein Datum wie 2027-01-31 sein, nicht {s}"))).transpose()
}

/// What a tool answers: text for people, and the same as data for the page.
#[derive(Default)]
struct Answer {
    content: Vec<Value>,
    data: Option<Value>,
}

impl Answer {
    fn text(t: impl Into<String>) -> Self {
        Self { content: vec![json!({ "type": "text", "text": t.into() })], data: None }
    }

    fn data(mut self, d: Value) -> Self {
        self.data = Some(d);
        self
    }
}

/// How a model answers: whether it is there, and a line for people.
async fn look(s: &AiServer, set_up: bool, setting: &str) -> (&'static str, String) {
    if !set_up {
        return ("off", format!("nicht eingerichtet ({setting})"));
    }
    match tokio::time::timeout(PATIENCE, s.models()).await {
        Err(_) => ("bad", "antwortet nicht".into()),
        Ok(Err(e)) => ("bad", e),
        Ok(Ok(m)) if !s.model.is_empty() && !m.contains(&s.model) => ("bad", format!("erreichbar, hat aber kein Modell „{}“", s.model)),
        Ok(Ok(_)) if !s.model.is_empty() => ("good", s.model.clone()),
        Ok(Ok(m)) => m.first().map_or(("bad", "erreichbar, nennt aber kein Modell".into()), |m| ("good", m.clone())),
    }
}

impl Tools {
    fn list(&self) -> Value {
        let input = |props: Value, needed: &[&str]| json!({ "type": "object", "properties": props, "required": needed, "additionalProperties": false });
        let mut all = vec![json!({ "name": "groschen_status", "title": "Groschen-Status", "description": "Zeigt, ob der Groschen-Server läuft, ob KI und Sprachmodell erreichbar sind und welche Einstellung fehlt.",
            "inputSchema": input(json!({}), &[]), "annotations": { "readOnlyHint": true } })];
        if !self.config.admin_tools {
            return json!({ "tools": all });
        }
        // the page belongs to this tool; platforms that know MCP Apps open it from here
        all.push(json!({ "name": "groschen_admin", "title": "Groschen verwalten", "description": "Öffnet die Verwaltung von Groschen: Personen, Geräte, Firmencode, Listen, Spesensätze und Sicherung. Belege zeigt sie nicht.",
            "inputSchema": input(json!({}), &[]), "annotations": { "readOnlyHint": true }, "_meta": { "ui": { "resourceUri": PAGE_URI } } }));
        let (s, person) = (|d: &str| json!({ "type": "string", "description": d }), json!({ "type": "string", "description": "Kennung der Person" }));
        // rights are given by whoever sits in front of the page, not by a model that has read something somewhere
        let mut tool = |name: &str, about: &str, props: Value, needed: &[&str], reads: bool, destroys: bool| {
            all.push(json!({ "name": name, "description": about, "inputSchema": input(props, needed), "annotations": { "readOnlyHint": reads, "destructiveHint": destroys },
                "_meta": { "ui": { "resourceUri": PAGE_URI, "visibility": ["app"] } } }));
        };
        tool("accept_person", "Bestätigt eine wartende Person.", json!({ "person": person }), &["person"], false, false);
        tool("reject_person", "Lehnt eine wartende Person ab.", json!({ "person": person }), &["person"], false, true);
        tool("assign_person", "Ordnet die Geräte einer wartenden Person jemandem zu, den es schon gibt.", json!({ "waiting": person, "person": person }), &["waiting", "person"], false, false);
        tool("set_person", "Ändert Name, Kostenstelle, Sperre oder Admin-Rechte einer Person.",
            json!({ "person": person, "name": s("Name"), "cost_center": s("Kennung der Kostenstelle, leer = keine"), "blocked": { "type": "boolean" }, "admin": { "type": "boolean" } }), &["person"], false, true);
        tool("remove_device", "Entfernt ein Gerät. Es verliert sofort den Zugang.", json!({ "device": s("Kennung des Geräts") }), &["device"], false, true);
        tool("show_company_code", "Zeigt den Firmencode.", json!({}), &[], true, false);
        tool("renew_company_code", "Ersetzt den Firmencode. Der alte gilt nicht mehr.", json!({}), &[], false, true);
        tool("set_company", "Ändert den Namen der Firma.", json!({ "name": s("Name") }), &["name"], false, false);
        tool("change_list", "Legt einen Eintrag einer Liste an oder ändert ihn.",
            json!({ "list": { "type": "string", "enum": ["categories", "cost_centers", "projects"] }, "id": s("Kennung; leer = neuer Eintrag"), "name": s("Name"), "number": s("Nummer, nur für Kostenstellen"), "retired": { "type": "boolean", "description": "Wird nicht mehr angeboten" } }), &["list"], false, false);
        tool("list_rates", "Zeigt die Spesensätze.", json!({}), &[], true, false);
        let (place, from) = (s("Kürzel des Orts, etwa FR-PARIS; leer = Deutschland"), s("Erster Tag, etwa 2027-01-01"));
        tool("set_rate", "Legt einen Spesensatz an oder ändert ihn. Beträge in Cent.",
            json!({ "place": place, "from": from, "name": s("Name des Orts"), "until": s("Letzter Tag, leer = bis auf Weiteres"), "full": { "type": "integer" }, "part": { "type": "integer" }, "night": { "type": "integer" } }), &["place", "from", "name", "full", "part", "night"], false, false);
        tool("remove_rate", "Löscht einen Spesensatz.", json!({ "place": place, "from": from }), &["place", "from"], false, true);
        tool("set_backup", "Stellt das Ziel der nächtlichen Sicherung ein und sichert sofort.",
            json!({ "kind": { "type": "string", "enum": ["webdav", "s3"] }, "url": s("Adresse"), "bucket": s("Nur S3"), "region": s("Nur S3"), "folder": s("Nur S3"), "user": s("Name oder Access Key"), "secret": s("Passwort oder Secret Key; leer = unverändert") }), &["kind", "url"], false, false);
        tool("remove_backup", "Beendet die nächtliche Sicherung. Was schon gesichert ist, bleibt.", json!({}), &[], false, true);
        tool("backup_now", "Sichert sofort.", json!({}), &[], false, false);
        json!({ "tools": all })
    }

    pub async fn status(&self) -> Result<(String, Value)> {
        let c = &self.config;
        let ((ai, ai_text), (dictation, dictation_text)) = tokio::join!(look(&c.ai, c.has_ai(), "AI_BASE_URL"), look(&c.dictation, c.has_dictation(), "DICTATION_BASE_URL"));
        let (word, running) = self.running.words();
        let waiting = self.store.waiting()?;
        let b = backup::status(&self.store)?;
        let target = backup::target(&self.store, c.backup.as_ref())?;
        let saved = match (&target, b.done) {
            (None, _) => "nicht eingerichtet".into(),
            _ if !b.problem.is_empty() => b.problem.clone(),
            (_, Some(t)) => format!("zuletzt {}", chrono::DateTime::from_timestamp(t, 0).unwrap_or_default().format("%d.%m.%Y %H:%M UTC")),
            _ => "steht noch aus".into(),
        };
        let text = [
            format!("Groschen-Server {}: {running}", env!("CARGO_PKG_VERSION")),
            format!("KI: {ai_text}"),
            format!("Diktat: {dictation_text}"),
            format!("Sicherung: {saved}"),
            format!("Warten auf Bestätigung: {waiting}"),
            format!("Noch zu lesen: {}", self.store.queued()?),
        ];
        let data = json!({ "running": word, "ai": { "state": ai, "text": ai_text, "plain": c.ai.is_plain() }, "dictation": { "state": dictation, "text": dictation_text, "plain": c.dictation.is_plain() } });
        Ok((text.join("\n"), data))
    }

    fn overview(&self) -> Result<Answer> {
        let s = &self.store;
        let people = s.everybody()?;
        let (files, count, database) = s.room()?;
        let (b, own) = (backup::status(s)?, backup::target(s, None)?);
        let t = own.clone().or_else(|| self.config.backup.clone());
        let list: Vec<Value> = people
            .iter()
            .map(|p| {
                let devices: Vec<_> = p.devices.iter().map(|d| json!({ "id": d.id, "name": d.name, "kind": d.kind, "added": d.added, "seen": d.seen })).collect();
                json!({ "id": p.person.id, "name": p.person.name, "access": p.person.access, "admin": p.person.admin, "cost_center": p.person.cost_center, "created": p.person.created, "devices": devices })
            })
            .collect();
        let active = people.iter().filter(|p| p.person.access == Access::Active).count();
        Ok(Answer::text(format!("{active} Personen, {} warten auf Bestätigung. Die Verwaltung öffnet sich als Seite.", s.waiting()?)).data(json!({
            "version": env!("CARGO_PKG_VERSION"), "now": s.now(), "company": s.company()?, "people": list, "lists": s.lists()?,
            "storage": { "files": files, "count": count, "database": database }, "queued": s.queued()?,
            // the secret stays here; the page only learns that there is one
            "backup": t.map(|t| json!({ "kind": t.kind, "url": t.url, "bucket": t.bucket, "region": t.region, "folder": t.folder, "user": t.user, "has_secret": !t.secret.is_empty(), "fixed": own.is_none(),
                "done": b.done, "problem": b.problem, "files": b.files, "wanted": backup::is_wanted(s).unwrap_or(false) })),
        })))
    }

    fn code(&self) -> Result<Answer> {
        let code = company_ticket(&self.store)?.to_text();
        let png = base64::engine::general_purpose::STANDARD.encode(qr_png(&code)?);
        let mut a = Answer::text(format!("Firmencode:\n\n{code}"));
        a.content.push(json!({ "type": "image", "data": png, "mimeType": "image/png" }));
        Ok(a.data(json!({ "code": code })))
    }

    fn change_list(&self, args: &Value) -> Result<()> {
        let (list, id, retired) = (needed(args, "list")?.to_string(), text(args, "id").unwrap_or(""), flag(args, "retired")?);
        let (name, number) = (text(args, "name"), text(args, "number"));
        let gone = || crate::store::Refused(groschen_link::proto::ErrorCode::Invalid, "Diesen Eintrag gibt es nicht mehr.".into());
        let item = |l: &mut Vec<Item>| {
            if id.is_empty() {
                l.push(Item { id: new_id(), name: name.unwrap_or("").into(), ..Default::default() });
                return Ok(());
            }
            let i = l.iter_mut().find(|i| i.id == id).ok_or_else(gone)?;
            (i.name, i.retired) = (name.map_or(i.name.clone(), Into::into), retired.unwrap_or(i.retired));
            Ok(())
        };
        match list.as_str() {
            "categories" => self.store.operator_lists(|l| item(&mut l.categories))?,
            "projects" => self.store.operator_lists(|l| item(&mut l.projects))?,
            "cost_centers" => self.store.operator_lists(|l| {
                if id.is_empty() {
                    l.cost_centers.push(CostCenter { id: new_id(), number: number.unwrap_or("").into(), name: name.unwrap_or("").into(), retired: false });
                    return Ok(());
                }
                let c = l.cost_centers.iter_mut().find(|c| c.id == id).ok_or_else(gone)?;
                (c.name, c.number, c.retired) = (name.map_or(c.name.clone(), Into::into), number.map_or(c.number.clone(), Into::into), retired.unwrap_or(c.retired));
                Ok(())
            })?,
            _ => bail!("diese Liste gibt es nicht: {list}"),
        }
        Ok(())
    }

    fn set_rate(&self, args: &Value) -> Result<()> {
        let place = text(args, "place").unwrap_or("").to_uppercase();
        if !place.chars().all(|c| c.is_alphanumeric() || c == '-') {
            bail!("Das Kürzel darf nur Buchstaben, Ziffern und Striche enthalten.");
        }
        let from = day(args, "from")?.context("Das Datum des Beginns fehlt.")?;
        let mut new = Rate { place, name: needed(args, "name")?.into(), from, until: day(args, "until")?, full: cents(args, "full")?, part: cents(args, "part")?, night: cents(args, "night")? };
        Ok(self.store.change_rates(|all| {
            match all.iter_mut().find(|r| (&r.place, r.from) == (&new.place, from)) {
                Some(r) => *r = new,
                None => {
                    // the one before ends the day before
                    for r in all.iter_mut().filter(|r| r.place == new.place && r.from < from && r.until.is_none_or(|u| u >= from)) {
                        r.until = from.pred_opt();
                    }
                    // and it ends itself before the next one begins
                    if let Some(next) = all.iter().filter(|r| r.place == new.place && r.from > from).map(|r| r.from).min()
                        && new.until.is_none_or(|u| u >= next)
                    {
                        new.until = next.pred_opt();
                    }
                    all.push(new);
                }
            }
            Ok(())
        })?)
    }

    async fn call(&self, name: &str, args: &Value) -> Result<Answer> {
        if name == "groschen_status" {
            let (text, data) = self.status().await?;
            return Ok(Answer::text(text).data(data));
        }
        if !self.config.admin_tools {
            bail!("dieses Werkzeug gibt es nicht: {name}");
        }
        let s = &self.store;
        match name {
            "groschen_admin" => return self.overview(),
            "show_company_code" => return self.code(),
            "list_rates" => return Ok(Answer::text("Spesensätze").data(json!({ "rates": s.rates()? }))),
            "accept_person" => s.operator_set(needed(args, "person")?, None, None, Some(Access::Active))?,
            "reject_person" => s.operator_reject(needed(args, "person")?)?,
            "assign_person" => s.operator_assign(needed(args, "waiting")?, needed(args, "person")?)?,
            "set_person" => {
                let (id, access) = (needed(args, "person")?, flag(args, "blocked")?.map(|b| if b { Access::Blocked } else { Access::Active }));
                s.operator_set(id, text(args, "name"), text(args, "cost_center"), access)?;
                if let Some(on) = flag(args, "admin")? {
                    s.set_admin(id, on)?;
                }
            }
            "remove_device" => s.operator_remove_device(needed(args, "device")?)?,
            "renew_company_code" => {
                s.renew_company_code()?;
                return self.code();
            }
            "set_company" => s.set_company(text(args, "name").unwrap_or(""))?,
            "change_list" => self.change_list(args)?,
            "set_rate" => self.set_rate(args)?,
            "remove_rate" => {
                let (place, from) = (text(args, "place").unwrap_or("").to_string(), day(args, "from")?);
                s.change_rates(|all| {
                    all.retain(|r| r.place != place || Some(r.from) != from);
                    Ok(())
                })?;
            }
            "set_backup" => {
                let of = |n: &str| text(args, n).unwrap_or("").to_string();
                let kind = if of("kind") == "s3" { Kind::S3 } else { Kind::Webdav };
                backup::set_target(s, Some(Target { kind, url: of("url"), bucket: of("bucket"), region: of("region"), folder: of("folder"), user: of("user"), secret: of("secret") }))?;
                backup::ask_for_one(s)?;
            }
            "remove_backup" => backup::set_target(s, None)?,
            "backup_now" => backup::ask_for_one(s)?,
            _ => bail!("dieses Werkzeug gibt es nicht: {name}"),
        }
        // never what, only that
        log(format_args!("administration: {name}"));
        Ok(Answer::text("Gespeichert."))
    }

    /// The answer to one message; None for notifications.
    pub async fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").filter(|i| !i.is_null())?;
        let params = msg.get("params").unwrap_or(&Value::Null);
        let error = |code: i32, text: String| Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": text } }));
        let result = match msg.get("method").and_then(Value::as_str) {
            Some("initialize") => {
                let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
                let v = if VERSIONS.contains(&asked) { asked } else { VERSIONS[0] };
                json!({ "protocolVersion": v, "capabilities": { "tools": {}, "resources": {} }, "serverInfo": { "name": "groschen", "title": "Groschen", "version": env!("CARGO_PKG_VERSION") } })
            }
            Some("ping") => json!({}),
            Some("tools/list") => self.list(),
            Some("tools/call") => match self.call(params.get("name").and_then(Value::as_str).unwrap_or(""), params.get("arguments").unwrap_or(&Value::Null)).await {
                Ok(Answer { content, data: Some(d) }) => json!({ "content": content, "structuredContent": d }),
                Ok(a) => json!({ "content": a.content }),
                Err(e) => json!({ "content": [{ "type": "text", "text": format!("{e:#}") }], "isError": true }),
            },
            Some("resources/list") => json!({ "resources": if self.config.admin_tools { vec![json!({ "uri": PAGE_URI, "name": "Groschen", "mimeType": PAGE_TYPE })] } else { vec![] } }),
            Some("resources/read") if self.config.admin_tools && params.get("uri").and_then(Value::as_str) == Some(PAGE_URI) => {
                json!({ "contents": [{ "uri": PAGE_URI, "mimeType": PAGE_TYPE, "text": PAGE, "_meta": { "ui": { "prefersBorder": false } } }] })
            }
            Some("resources/read") => return error(-32002, "Resource not found".into()),
            // an answer to a question this server never asks
            None => return None,
            Some(m) => return error(-32601, format!("unknown method {m}")),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    /// Serves until the other side closes the input.
    pub async fn run(&self) -> Result<()> {
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        let mut out = tokio::io::stdout();
        while let Some(line) = lines.next_line().await? {
            if line.trim().is_empty() {
                continue;
            }
            let answer = match serde_json::from_str::<Value>(&line) {
                Ok(m) => self.handle(&m).await,
                Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
            };
            if let Some(a) = answer {
                out.write_all(format!("{a}\n").as_bytes()).await?;
                out.flush().await?;
            }
        }
        Ok(())
    }
}
