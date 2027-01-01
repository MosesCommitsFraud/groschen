use anyhow::{Context, Result, bail};
use groschen_link::proto::{DeviceKind, NewDevice, PersonDevices};
use groschen_link::{Link, Ticket, ai, net};
use groschen_model::{Access, file_id};
use groschen_server::backup;
use groschen_server::config::Config;
use groschen_server::mcp::{Running, State, Tools};
use groschen_server::reading::Ai;
use groschen_server::server::{self, log};
use groschen_server::store::{CODE_MINUTES, Store};
use serde_json::json;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HELP: &str = "Groschen-Server

groschen-server [--config groschen.toml] <Befehl>

  serve              läuft, bis er beendet wird
  mcp                wie serve, dazu die Verwaltungsseite und Werkzeuge über stdio (MCP)
  status             was läuft und was fehlt
  check              KI und Sprachmodell ausprobieren
  company-code       der Firmencode als Text und QR-Code
  people             Personen und Geräte
  new-person <Name>  Person ohne Warten anlegen, mit einem Code für ihr erstes Gerät
  accept <Person>    eine wartende Person bestätigen
  admin <Person>     Admin-Rechte geben; mit --off am Ende wieder nehmen
  backup             jetzt sichern
  restore [Tag]      eine Sicherung zurückspielen, die neueste oder die von 2027-01-31. Der Server darf nicht laufen.
                     --replace legt beiseite, was schon da ist
  try <Code>         auf einem anderen Rechner: den Weg zum Server ausprobieren

Person: Name oder Anfang der Kennung aus „people“.

Einstellungen: AI_BASE_URL, AI_MODEL, AI_API_KEY, AI_SCHEMA_IN_PROMPT, AI_CA_CERT, DICTATION_BASE_URL,
DICTATION_MODEL, DICTATION_API_KEY, RELAY_URL, READING_AT_ONCE, EXCHANGE_RATES, GROSCHEN_DATA, GROSCHEN_ADMIN_TOOLS,
BACKUP_KIND (webdav, s3), BACKUP_URL, BACKUP_BUCKET, BACKUP_REGION, BACKUP_FOLDER, BACKUP_USER, BACKUP_SECRET";

/// Two servers on the same data would answer with the same identity and lose devices to each other.
fn lock(dir: &Path) -> Result<Option<File>> {
    std::fs::create_dir_all(dir).with_context(|| format!("{} anlegen", dir.display()))?;
    let f = File::create(dir.join("server.lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e).context("Datenordner sperren"),
    }
}

async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("signals");
        tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await.ok();
}

async fn check(c: &Config) -> Result<()> {
    if !c.has_ai() && !c.has_dictation() {
        bail!("weder AI_BASE_URL noch DICTATION_BASE_URL ist gesetzt");
    }
    if c.has_ai() {
        let models = c.ai.models().await.map_err(anyhow::Error::msg)?;
        println!("KI erreichbar. Modelle: {}", models.join(", "));
        if !c.ai.model.is_empty() && !models.contains(&c.ai.model) {
            bail!("der Server hat kein Modell {} (AI_MODEL)", c.ai.model);
        }
        let schema = json!({ "type": "object", "properties": { "merchant": { "type": "string" }, "cents": { "type": "integer" } }, "required": ["merchant", "cents"], "additionalProperties": false });
        let q = ai::Question { task: "check".into(), system: "Du liest Belege aus.".into(), prompt: "Backstube Morgenrot, Summe 9,20 EUR. Nenne Händler und Betrag in Cent.".into(), pictures: vec![], schema };
        let a = c.ai.ask(&q, Duration::from_secs(120)).await?;
        println!("Antwort von {}: {}", a.model, a.data);
        if !c.ai.schema_in_prompt && !a.structured {
            println!("Der Server beachtet response_format nicht. Es geht, aber AI_SCHEMA_IN_PROMPT=on spart Fehlversuche.");
        }
    }
    if c.has_dictation() {
        let started = Instant::now();
        let (_, model) = c.dictation.transcribe(&ai::silence(), Some("de"), Duration::from_secs(120)).await.map_err(anyhow::Error::msg).context("Diktat")?;
        println!("Diktat: {model}, {} ms", started.elapsed().as_millis());
    }
    println!("Alles in Ordnung.");
    Ok(())
}

/// Proves the way from outside, without an app. GROSCHEN_RELAY_ONLY=1 forces the detour over the relay.
async fn try_out(code: &str) -> Result<()> {
    let t = Ticket::parse(code).context("dieser Code ist unvollständig oder nicht von Groschen")?;
    let key = net::new_secret();
    let link = Link::new(&key, t.server).await?;
    let (started, device) = (Instant::now(), NewDevice { name: "Verbindungstest".into(), kind: DeviceKind::Computer });
    let me = if t.company { link.join(&t.code, "Verbindungstest", device).await? } else { link.join_own(&t.code, device).await? };
    println!("Verbindung: in Ordnung, {} ms, Server {}", started.elapsed().as_millis(), me.version);
    let result = async {
        if t.company {
            println!("Ablage und Diktat: erst nach der Bestätigung. Mit einem Code aus „new-person“ oder der App geht es gleich.");
        } else {
            let data: Vec<u8> = (0..40_000).flat_map(|_| net::new_secret()).collect();
            let (file, size) = (file_id(&data), data.len() as u64);
            for (p, d) in data.chunks(groschen_link::proto::PIECE).enumerate() {
                link.put_piece(&file, size, p as u32, d.into()).await?;
            }
            let mut back = vec![];
            for p in 0..groschen_link::proto::pieces(size) {
                back.extend(link.get_piece(&file, p).await?.0);
            }
            if back != data {
                bail!("der Server hat etwas anderes zurückgegeben als gespeichert wurde");
            }
            println!("Ablage: in Ordnung");
            println!("KI: {}", if me.ai { "eingerichtet" } else { "nicht eingerichtet" });
            if me.dictation {
                let started = Instant::now();
                link.transcribe(ai::silence(), Some("de")).await?;
                println!("Diktat: in Ordnung, {} ms", started.elapsed().as_millis());
            } else {
                println!("Diktat: nicht eingerichtet");
            }
        }
        println!("Weg: {}", match link.is_direct().await { Some(true) => "direkt", Some(false) => "über das Relay", None => "unbekannt" });
        Ok(())
    }
    .await;
    // the test device goes away whatever happened
    link.remove_device(&net::device_id(&key)).await.ok();
    link.close().await;
    result
}

fn main() -> Result<()> {
    groschen_reading::isolate();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut file = std::env::var_os("GROSCHEN_CONFIG").map(PathBuf::from);
    if let Some(i) = args.iter().position(|a| a == "--config") {
        if i + 1 >= args.len() {
            bail!("--config braucht eine Datei");
        }
        file = Some(args.remove(i + 1).into());
        args.remove(i);
    }
    let command = args.first().map_or("", String::as_str);
    if matches!(command, "" | "help" | "-h" | "--help") {
        println!("{HELP}");
        return Ok(());
    }
    if matches!(command, "version" | "--version") {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let config = Config::load(file.as_deref())?;
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run(command, &args[1..], config))
}

/// By name or by the beginning of the id.
fn find(store: &Store, args: &[String]) -> Result<PersonDevices> {
    let wanted = args.iter().filter(|a| !a.starts_with("--")).cloned().collect::<Vec<_>>().join(" ");
    if wanted.is_empty() {
        bail!("welche Person?");
    }
    let mut all = store.everybody()?;
    all.retain(|p| p.person.name.to_lowercase() == wanted.to_lowercase() || wanted.len() >= 4 && p.person.id.starts_with(&wanted.to_uppercase()));
    match all.len() {
        1 => Ok(all.remove(0)),
        0 => bail!("es gibt niemanden mit dem Namen oder der Kennung {wanted}"),
        _ => bail!("{wanted} gibt es mehrmals; bitte die Kennung aus „people“ nehmen"),
    }
}

async fn run(command: &str, args: &[String], config: Config) -> Result<()> {
    match command {
        "try" => return try_out(args.first().context("welcher Code? groschen-server try GR1-…")?).await,
        "check" => return check(&config).await,
        "restore" => return restore(args, &config).await,
        "serve" | "mcp" | "status" | "company-code" | "people" | "new-person" | "accept" | "admin" | "backup" => {}
        _ => bail!("den Befehl {command} gibt es nicht\n\n{HELP}"),
    }
    let store = Arc::new(Store::open(&config.data)?);
    match command {
        "serve" => {
            let Some(_lock) = lock(&config.data)? else { bail!("ein anderer Server benutzt {} schon", config.data.display()) };
            let (router, _server) = server::start(config.clone(), store.clone(), reader(&config)).await?;
            log(format_args!("ready, id {}", router.endpoint().id()));
            stop_signal().await;
            log(format_args!("stopping"));
            store.stops_well().ok();
            router.shutdown().await.ok();
        }
        "mcp" => {
            let running = State::new(Running::Elsewhere);
            let devices = tokio::spawn(answer_devices(config.clone(), store.clone(), running.clone()));
            let here = running.clone();
            let tools = Tools { config, store: store.clone(), running };
            // a platform ends it by closing the input, docker by a signal
            let ended = tokio::select! { r = tools.run() => r, _ = stop_signal() => Ok(()) };
            // another one of these may be the one that reads
            if here.is(Running::Here) {
                store.stops_well().ok();
            }
            ended?;
            devices.abort();
        }
        "backup" => {
            let t = backup::target(&store, config.backup.as_ref())?.context("es ist kein Sicherungsziel eingerichtet")?;
            backup::run(&store, t, &config.ai.ca_cert).await?;
            println!("Gesichert: {} Dateien.", backup::status(&store)?.files);
        }
        "company-code" => show(&server::company_ticket(&store)?)?,
        "people" => {
            for p in store.everybody()? {
                let word = match p.person.access {
                    Access::Waiting => "wartet",
                    Access::Active if p.person.admin => "Admin",
                    Access::Active => "aktiv",
                    Access::Blocked => "gesperrt",
                };
                println!("{}  {}  {word}  {}", &p.person.id[..8], p.person.name, p.devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", "));
            }
        }
        "new-person" => {
            show(&server::add_person(&store, &args.join(" "))?)?;
            println!("Gilt einmal, {CODE_MINUTES} Minuten lang, für das erste Gerät.");
        }
        "accept" => {
            let p = find(&store, args)?.person;
            store.operator_set(&p.id, None, None, Some(Access::Active))?;
            println!("{} ist bestätigt.", p.name);
        }
        "admin" => {
            let (p, on) = (find(&store, args)?.person, !args.iter().any(|a| a == "--off"));
            store.set_admin(&p.id, on)?;
            println!("{} ist {}.", p.name, if on { "jetzt Admin" } else { "kein Admin mehr" });
        }
        _ => {
            println!("Groschen-Server {}", env!("CARGO_PKG_VERSION"));
            println!("Läuft: {}", if lock(&config.data)?.is_none() { "ja" } else { "nein" });
            println!("Personen: {}, davon warten {}", store.everybody()?.len(), store.waiting()?);
            println!("KI: {}", if config.has_ai() { config.ai.models().await.map_or_else(|e| e, |_| "erreichbar".into()) } else { "nicht eingerichtet (AI_BASE_URL)".into() });
            println!("Diktat: {}", if config.has_dictation() { config.dictation.models().await.map_or_else(|e| e, |_| "erreichbar".into()) } else { "nicht eingerichtet (DICTATION_BASE_URL)".into() });
        }
    }
    Ok(())
}

fn reader(config: &Config) -> Arc<Ai> {
    Arc::new(Ai(config.has_ai().then(|| config.ai.clone())))
}

/// A platform may start several of these, one per conversation: one answers the devices, and when it ends the next
/// takes over.
async fn answer_devices(config: Config, store: Arc<Store>, running: State) {
    loop {
        match lock(&config.data) {
            Ok(Some(_lock)) => {
                running.set(Running::Starting);
                match server::start(config.clone(), store.clone(), reader(&config)).await {
                    Ok((router, _server)) => {
                        log(format_args!("ready, id {}", router.endpoint().id()));
                        running.set(Running::Here);
                        router.endpoint().closed().await;
                    }
                    Err(e) => log(format_args!("start failed: {e:#}")),
                }
                running.set(Running::No);
            }
            Ok(None) => running.set(Running::Elsewhere),
            Err(e) => {
                running.set(Running::No);
                log(format_args!("{e:#}"));
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn restore(args: &[String], config: &Config) -> Result<()> {
    let Some(_lock) = lock(&config.data)? else { bail!("der Server läuft noch; bitte zuerst beenden") };
    let day = args.iter().find(|a| !a.starts_with("--")).map(|a| a.parse().with_context(|| format!("{a} ist kein Tag wie 2027-01-31"))).transpose()?;
    let replace = args.iter().any(|a| a == "--replace");
    let target = match &config.backup {
        Some(t) => t.clone(),
        // the old database may still know it
        None if config.data.join("groschen.db").exists() => backup::target(&Store::open(&config.data)?, None)?.context("bitte BACKUP_URL und die übrigen BACKUP_-Einstellungen setzen")?,
        None => bail!("bitte BACKUP_URL und die übrigen BACKUP_-Einstellungen setzen"),
    };
    let (day, files, missing) = backup::restore(&config.data, target, &config.ai.ca_cert, day, replace).await?;
    println!("Zurückgespielt: Stand vom {day}, {files} Dateien.");
    if !missing.is_empty() {
        println!("{} Dateien fehlen in der Sicherung:\n{}", missing.len(), missing.join("\n"));
    }
    println!("Das Sicherungsziel muss auf der Verwaltungsseite neu eingetragen werden.");
    Ok(())
}

fn show(t: &Ticket) -> Result<()> {
    let code = t.to_text();
    let qr = qrcode::QrCode::with_error_correction_level(&code, qrcode::EcLevel::L)?;
    println!("{}\n{code}\n", render(&qr));
    Ok(())
}

/// Two rows of the code per line, dark on light whatever the colours of the terminal.
fn render(qr: &qrcode::QrCode) -> String {
    let (n, c) = (qr.width() as i32, qr.to_colors());
    let dark = |x: i32, y: i32| x >= 0 && y >= 0 && x < n && y < n && c[(y * n + x) as usize] == qrcode::Color::Dark;
    let mut out = String::new();
    for y in (-2..n + 2).step_by(2) {
        out.push_str("\x1b[30;107m");
        for x in -2..n + 2 {
            out.push(match (dark(x, y), dark(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                _ => ' ',
            });
        }
        out.push_str("\x1b[0m\n");
    }
    out
}
