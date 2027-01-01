//! Reads one file with a real AI and shows what came out:
//! `cargo run -p groschen-reading --example try -- <file> ["what was said"]`
//!
//! The address is in `.env.local` at the top of the repo or in the environment: AI_BASE_URL, AI_API_KEY, and if wanted
//! AI_MODEL and AI_CA_CERT (a PEM file). Nothing is stored.

use groschen_link::ai::AiServer;
use groschen_model::{FileRef, Lists, Receipt, file_id, format, rules};
use groschen_reading::{Context, Files, fetch_rates, read};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

struct Disk(HashMap<String, Vec<u8>>);

impl Files for Disk {
    fn load(&self, id: &str) -> Option<Vec<u8>> {
        self.0.get(id).cloned()
    }
}

/// Also found from a worktree inside the checkout.
fn env_file() -> Option<PathBuf> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.ancestors().map(|d| d.join(".env.local")).find(|f| f.is_file())
}

fn setting(name: &str) -> String {
    std::env::var(name).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| {
        let text = env_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        text.lines().filter_map(|l| l.trim().trim_start_matches("export ").split_once('=')).find(|(k, _)| k.trim() == name).map(|(_, v)| v.trim().trim_matches(['"', '\'']).to_string()).unwrap_or_default()
    })
}

fn kind(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "xml" => "text/xml",
        _ => "application/octet-stream",
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (path, spoken) = match &args[..] {
        [path] => (path, String::new()),
        [path, spoken] => (path, spoken.clone()),
        _ => return eprintln!("cargo run -p groschen-reading --example try -- <Datei> [\"Diktat\"]"),
    };
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => return eprintln!("{path}: {e}"),
    };
    let base_url = setting("AI_BASE_URL");
    let ca_cert = std::fs::read_to_string(setting("AI_CA_CERT")).unwrap_or_default();
    let server = AiServer { base_url, api_key: setting("AI_API_KEY"), model: setting("AI_MODEL"), ca_cert, ..Default::default() };
    if server.base_url.is_empty() {
        eprintln!("Ohne KI: AI_BASE_URL fehlt in .env.local. Nur E-Rechnungen lassen sich so lesen.");
    }
    let id = file_id(&data);
    let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let file = FileRef { id: id.clone(), name, kind: kind(path).into(), size: data.len() as u64, ..Default::default() };
    let now = chrono::Local::now();
    let receipt = Receipt { created: now.timestamp(), files: vec![file], spoken, ..Default::default() };
    let rates = fetch_rates().await.inspect_err(|e| eprintln!("{e}")).unwrap_or_default();
    let ctx = Context { lists: Lists::preset(), today: now.date_naive(), rates, ..Default::default() };
    let start = std::time::Instant::now();
    let found = read(&receipt, &Disk([(id, data)].into()), &ctx, Some(&server).filter(|s| !s.base_url.is_empty())).await;
    println!("{:.1} s", start.elapsed().as_secs_f32());
    let found = match found {
        Ok(f) => f,
        Err(e) => return println!("{e:?}"),
    };
    println!("Modell: {}\n", found.model);
    let currency = rules::take(&receipt, &found, 0, &ctx.lists).0.currency().to_string();
    for (c, mark) in found.values.iter().filter(|(c, m)| !c.is_empty() || !m.doubt.is_empty()) {
        let doubt = if mark.doubt.is_empty() { String::new() } else { format!("   ? {}", mark.doubt) };
        println!("{:<20} {}{doubt}", c.field().label(), rules::show(c, &ctx.lists, &currency));
        if let groschen_model::Change::Taxes(t) = c {
            t.iter().for_each(|t| println!("{:<20}   {} netto {}", "", format::rate(t.rate), format::amount(t.net, &currency)));
        }
    }
    for h in &found.hints {
        println!("\n{:?}: {}", h.kind, h.text);
    }
}
