//! Asking an OpenAI-compatible server: a language model, or a model that turns speech into text.

use crate::llm::{self, ResponseFormatMode};
use base64::Engine;
use serde_json::Value;
use std::net::IpAddr;
use std::time::Duration;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AiServer {
    pub base_url: String,
    pub api_key: String,
    /// Empty = the first one the server names, for speech the first one that can listen.
    pub model: String,
    /// Puts the schema into the prompt right away, for servers that drop `response_format` without saying so.
    pub schema_in_prompt: bool,
    /// Certificates (PEM) to trust besides the well-known ones, for a server with one from its own company or network.
    pub ca_cert: String,
}

/// What to ask. The answer is a JSON object that follows `schema`.
#[derive(Debug, Clone, Default)]
pub struct Question {
    /// A short word for the server's log and the name of the schema: "receipt".
    pub task: String,
    pub system: String,
    pub prompt: String,
    /// In this order before the prompt.
    pub pictures: Vec<Picture>,
    pub schema: Value,
}

#[derive(Debug, Clone)]
pub struct Picture {
    /// "image/jpeg"
    pub kind: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AiError {
    /// Not there, not ready or too slow: the same question may work later.
    #[error("{0}")]
    Unreachable(String),
    /// The model does not take pictures: ask again with text only.
    #[error("Das Modell kann keine Bilder lesen.")]
    Blind,
    /// Asking the same again will not help.
    #[error("{0}")]
    Failed(String),
}

pub struct AiAnswer {
    pub data: Value,
    pub model: String,
    /// False when the server only answered properly with the schema in the prompt.
    pub structured: bool,
}

/// Unencrypted HTTP is only acceptable inside one's own network.
pub fn is_safe_address(base: &str) -> bool {
    if base.starts_with("https://") {
        return true;
    }
    let Some(rest) = base.strip_prefix("http://") else { return false };
    let host = rest.split('/').next().unwrap_or("").rsplit_once('@').map_or(rest.split('/').next().unwrap_or(""), |x| x.1);
    let host = if let Some(v6) = host.strip_prefix('[') { v6.split(']').next().unwrap_or("") } else { host.rsplit_once(':').map_or(host, |x| x.0) };
    match host.parse() {
        Ok(ip) => is_own_network(ip),
        Err(_) => !host.is_empty() && (!host.contains('.') || [".local", ".lan", ".home", ".internal", ".home.arpa", ".ts.net"].iter().any(|s| host.ends_with(s))),
    }
}

fn is_own_network(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            // 100.64/10: addresses of a VPN such as Tailscale
            ip.is_private() || ip.is_loopback() || ip.is_link_local() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// The certificates in a PEM text. Forms with a single line swallow the line breaks, so they are not needed.
fn certificates(pem: &str) -> Option<Vec<reqwest::Certificate>> {
    let certs = pem.split("-----BEGIN CERTIFICATE-----").skip(1).map(|c| {
        // some forms write a line break as \n
        let text: String = c.split("-----END").next()?.replace("\\n", "").split_whitespace().collect();
        reqwest::Certificate::from_der(&base64::engine::general_purpose::STANDARD.decode(text).ok()?).ok()
    });
    certs.collect::<Option<Vec<_>>>().filter(|c| !c.is_empty())
}

/// Why a request did not get through, in words for a person. What is not known stays as it is.
pub fn cause(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        return "keine Antwort".into();
    }
    let mut e: &dyn std::error::Error = e;
    while let Some(s) = e.source() {
        e = s;
    }
    in_words(e.to_string(), e.downcast_ref::<std::io::Error>().map(std::io::Error::kind))
}

fn in_words(text: String, kind: Option<std::io::ErrorKind>) -> String {
    use std::io::ErrorKind::*;
    let low = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    match kind {
        Some(ConnectionRefused) => "dort antwortet nichts",
        Some(TimedOut) => "keine Antwort",
        Some(HostUnreachable | NetworkUnreachable | NetworkDown) => "kein Weg dorthin",
        _ if has(&["lookup", "dns", "name or service not known", "no such host"]) => "die Adresse ist unbekannt",
        _ if has(&["certificate", "unknownissuer"]) => "das Zertifikat wird nicht anerkannt",
        _ => return text,
    }
    .into()
}

/// Unencrypted requests stay in one's own network: what an address says is not enough, where it leads counts.
pub async fn http_client(base: &str, ca_cert: &str, timeout: Duration) -> Result<reqwest::Client, String> {
    crate::net::init_tls();
    let mut b = reqwest::Client::builder().timeout(timeout).connect_timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none());
    if !ca_cert.trim().is_empty() {
        let own = certificates(ca_cert).ok_or_else(|| "Das eigene Zertifikat ist nicht lesbar. Es muss mit -----BEGIN CERTIFICATE----- beginnen.".to_string())?;
        b = b.tls_certs_merge(own);
    }
    if !is_safe_address(base) {
        let url = reqwest::Url::parse(base).map_err(|e| e.to_string())?;
        let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']).to_string();
        let addrs: Vec<_> = tokio::net::lookup_host((host.as_str(), url.port_or_known_default().unwrap_or(80))).await.map_err(|_| format!("{base} ist nicht erreichbar (die Adresse ist unbekannt)."))?.collect();
        if url.scheme() != "http" || !addrs.iter().all(|a| is_own_network(a.ip())) {
            return Err(format!("{base} liegt außerhalb deines Netzes und wäre unverschlüsselt. Bitte eine Adresse mit https:// eintragen."));
        }
        // exactly the ones just looked at
        b = b.resolve_to_addrs(&host, &addrs);
    }
    b.build().map_err(|e| cause(&e))
}

impl AiServer {
    fn base(&self) -> Result<String, String> {
        let base = llm::normalize_base_url(&self.base_url);
        if base.is_empty() { Err("Keine gültige Adresse des KI-Servers eingestellt.".into()) } else { Ok(base) }
    }

    /// Whether requests go there unencrypted.
    pub fn is_plain(&self) -> bool {
        self.base().is_ok_and(|b| b.starts_with("http://"))
    }

    async fn client(&self, base: &str, timeout: Duration) -> Result<reqwest::Client, String> {
        http_client(base, &self.ca_cert, timeout).await
    }

    async fn send(&self, req: reqwest::RequestBuilder, base: &str) -> Result<(u16, String), String> {
        let req = if self.api_key.is_empty() { req } else { req.bearer_auth(&self.api_key) };
        let fail = |e: reqwest::Error| {
            if e.is_timeout() {
                "Der KI-Server hat nicht rechtzeitig geantwortet.".to_string()
            } else {
                format!("{base} ist nicht erreichbar ({}).", cause(&e))
            }
        };
        let mut res = req.send().await.map_err(fail)?;
        let status = res.status().as_u16();
        let mut body = vec![];
        while let Some(c) = res.chunk().await.map_err(fail)? {
            body.extend_from_slice(&c);
            if body.len() > 8 * 1024 * 1024 {
                return Err("Die Antwort des KI-Servers ist zu groß.".into());
            }
        }
        match status {
            401 | 403 => Err(format!("Der KI-Server lehnt den API-Schlüssel ab (HTTP {status}).")),
            _ => Ok((status, String::from_utf8_lossy(&body).into_owned())),
        }
    }

    pub async fn models(&self) -> Result<Vec<String>, String> {
        let base = self.base()?;
        let (status, text) = self.send(self.client(&base, Duration::from_secs(20)).await?.get(format!("{base}/models")), &base).await?;
        if status != 200 {
            return Err(format!("Der KI-Server meldet HTTP {status}: {}", llm::error_detail(&text)));
        }
        serde_json::from_str(&text)
            .ok()
            .and_then(|v| llm::parse_model_ids(&v))
            .ok_or_else(|| "Unter der Adresse antwortet kein KI-Server.".into())
    }

    /// The model to use: the set one, or the one that is running.
    async fn chat_model(&self) -> Result<String, AiError> {
        if !self.model.is_empty() {
            return Ok(self.model.clone());
        }
        self.models().await.map_err(AiError::Unreachable)?.into_iter().next().ok_or_else(|| AiError::Unreachable("Der KI-Server meldet keine Modelle.".into()))
    }

    pub async fn ask(&self, q: &Question, timeout: Duration) -> Result<AiAnswer, AiError> {
        let base = self.base().map_err(AiError::Failed)?;
        let model = self.chat_model().await?;
        let http = self.client(&base, timeout).await.map_err(AiError::Unreachable)?;
        let url = format!("{base}/chat/completions");
        let modes: &[ResponseFormatMode] = if self.schema_in_prompt { &[ResponseFormatMode::None] } else { &[ResponseFormatMode::JsonSchema, ResponseFormatMode::JsonObject, ResponseFormatMode::None] };
        let mut last = String::new();
        let mut refused = 0;
        for mode in modes {
            let body = llm::build_chat_body(&model, q, *mode);
            let (status, text) = self.send(http.post(&url).json(&body), &base).await.map_err(AiError::Unreachable)?;
            let detail = || llm::error_detail(&text);
            match status {
                200 => {}
                400 | 404 | 415 | 422 | 500 | 501 if !q.pictures.is_empty() && llm::is_blind(&detail()) => return Err(AiError::Blind),
                // does not know this way of asking for a format: the next, simpler one
                400 | 422 => {
                    last = detail();
                    refused += 1;
                    continue;
                }
                404 => return Err(AiError::Unreachable(format!("Der KI-Server kennt das Modell „{model}“ oder die Adresse nicht (HTTP 404)."))),
                413 => return Err(AiError::Failed("Der Beleg ist zu groß für den KI-Server.".into())),
                _ => return Err(AiError::Unreachable(format!("Der KI-Server meldet HTTP {status}: {}", detail()))),
            }
            let answer = serde_json::from_str::<Value>(&text).ok();
            let content = answer.as_ref().and_then(llm::completion_text).unwrap_or_default();
            let used = answer.as_ref().and_then(|a| a.get("model")).and_then(Value::as_str).unwrap_or(&model).to_string();
            match llm::parse_local_answer(&content) {
                Ok(data) if fits(&data, &q.schema, *mode == ResponseFormatMode::JsonSchema) => return Ok(AiAnswer { data, model: used, structured: *mode == ResponseFormatMode::JsonSchema }),
                // took the format without an error and then ignored it
                _ => last = "die Antwort hat nicht das verlangte Format".into(),
            }
        }
        // refused whatever the format: it may be the pictures, without saying so
        if refused == modes.len() && !q.pictures.is_empty() {
            return Err(AiError::Blind);
        }
        Err(AiError::Failed(format!("Der KI-Server hat keine brauchbare Antwort gegeben ({last}).")))
    }

    /// The models to try for speech. The set one, as long as the server has it: the model behind an address may be
    /// swapped. Otherwise all it names, because a list does not say which of them can listen.
    async fn speech_models(&self) -> Result<Vec<String>, String> {
        match self.models().await {
            Ok(m) if !self.model.is_empty() && m.contains(&self.model) => Ok(vec![self.model.clone()]),
            Ok(m) if !m.is_empty() => Ok(m),
            Ok(_) if self.model.is_empty() => Err("Der KI-Server meldet keine Modelle.".into()),
            Err(e) if self.model.is_empty() => Err(e),
            // has no list, but maybe the model
            _ => Ok(vec![self.model.clone()]),
        }
    }

    /// Sends a recording (WAV) to `/audio/transcriptions` and returns the text and the model it is from.
    pub async fn transcribe(&self, audio: &[u8], language: Option<&str>, timeout: Duration) -> Result<(String, String), String> {
        let base = self.base()?;
        let http = self.client(&base, timeout).await?;
        let mut refused = None;
        for model in self.speech_models().await? {
            let mut fields = vec![("model", model.as_str()), ("response_format", "json"), ("temperature", "0")];
            fields.extend(language.map(|l| ("language", l)));
            let (kind, body) = form(&fields, audio);
            let (status, text) = self.send(http.post(format!("{base}/audio/transcriptions")).header("content-type", kind).body(body), &base).await?;
            let e = match status {
                200 => return spoken(&text).map(|t| (t, model)).ok_or_else(|| "Das Sprachmodell hat keinen Text geliefert.".into()),
                404 => format!("Unter {base} gibt es kein Sprachmodell „{model}“ (HTTP 404)."),
                413 => return Err("Die Aufnahme ist zu lang für das Sprachmodell.".into()),
                _ => format!("Das Sprachmodell meldet HTTP {status}: {}", llm::error_detail(&text)),
            };
            // maybe this one cannot listen, but the next one can
            if !matches!(status, 400 | 404 | 422) {
                return Err(e);
            }
            refused.get_or_insert(e);
        }
        Err(refused.unwrap_or_default())
    }
}

/// A multipart form with a recording as its file, and its content type.
fn form(fields: &[(&str, &str)], audio: &[u8]) -> (String, Vec<u8>) {
    // must not occur in the content; nobody can put this one into a recording by chance
    const EDGE: &str = "----groschen-dictation-7f3a9c";
    let mut body = Vec::with_capacity(audio.len() + 1024);
    for (name, value) in fields {
        body.extend_from_slice(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
    }
    body.extend_from_slice(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"diktat.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes());
    body.extend_from_slice(audio);
    body.extend_from_slice(format!("\r\n--{EDGE}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={EDGE}"), body)
}

/// The text of an answer: `text` (OpenAI), `transcript`, or the bare text.
fn spoken(answer: &str) -> Option<String> {
    let answer = answer.trim();
    if !answer.starts_with('{') {
        return Some(answer.into());
    }
    let v: Value = serde_json::from_str(answer).ok()?;
    ["text", "transcript"].iter().find_map(|k| v.get(k)?.as_str()).map(|t| t.trim().into())
}

/// A second of silence, to try a speech model with.
pub fn silence() -> Vec<u8> {
    const RATE: u32 = 16_000;
    let size = RATE * 2;
    let mut wav = Vec::with_capacity(size as usize + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    for x in [1u16, 1] {
        wav.extend_from_slice(&x.to_le_bytes());
    }
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&size.to_le_bytes());
    for x in [2u16, 16] {
        wav.extend_from_slice(&x.to_le_bytes());
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&size.to_le_bytes());
    wav.resize(size as usize + 44, 0);
    wav
}

/// Whether the required fields of the outermost object are there. Where nothing forces a model to follow the schema it
/// leaves out what it did not find: then half of them are enough to see that it has understood.
fn fits(v: &Value, schema: &Value, strict: bool) -> bool {
    let all: Vec<&str> = schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let there = all.iter().filter(|k| v.get(**k).is_some()).count();
    if strict { there == all.len() } else { there * 2 >= all.len() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pictures_go_before_the_question() {
        let q = Question { task: "receipt".into(), system: "S".into(), prompt: "P".into(), pictures: vec![Picture { kind: "image/png".into(), data: vec![1, 2, 3] }], schema: json!({"type": "object"}) };
        let b = llm::build_chat_body("m", &q, ResponseFormatMode::JsonSchema);
        let c = &b["messages"][1]["content"];
        assert_eq!((c[0]["image_url"]["url"].as_str().unwrap(), c[1]["text"].as_str().unwrap()), ("data:image/png;base64,AQID", "P"));
        assert_eq!(b["response_format"]["json_schema"]["name"], "groschen_receipt");
        let b = llm::build_chat_body("m", &Question { pictures: vec![], ..q }, ResponseFormatMode::None);
        assert!(b["messages"][1]["content"] == "P" && b["messages"][0]["content"].as_str().unwrap().contains("JSON-Schema"));
        assert!(llm::is_blind("Qwen3-8B is not a multimodal model") && !llm::is_blind("response_format is not supported"));
    }

    #[test]
    fn text_of_a_recording() {
        assert_eq!(spoken(r#"{"text":" Milch kaufen. ","usage":{}}"#).as_deref(), Some("Milch kaufen."));
        assert_eq!(spoken(r#"{"transcript":""}"#).as_deref(), Some(""));
        assert_eq!(spoken("Milch\n").as_deref(), Some("Milch"));
        assert_eq!(spoken(r#"{"error":"x"}"#), None);
        assert_eq!(silence().len(), 32_044);
    }

    #[test]
    fn plain_http_only_at_home() {
        for ok in ["https://api.example.com/v1", "http://192.168.1.5:8000/v1", "http://ki-server:8000/v1", "http://box.local/v1", "http://[::1]:80/v1", "http://127.0.0.1/v1", "http://100.101.1.2/v1"] {
            assert!(is_safe_address(ok), "{ok}");
        }
        for bad in ["http://api.example.com/v1", "http://8.8.8.8/v1", "http://192.168.1.5.example.com/v1", "ftp://x", "", "http://box.local@evil.example/v1", "http://100.200.1.1/v1"] {
            assert!(!is_safe_address(bad), "{bad}");
        }
    }
}

#[cfg(test)]
mod causes {
    use super::*;

    #[tokio::test]
    async fn are_told_in_german() {
        let why = async |url: &str| cause(&http_client("https://x.invalid", "", Duration::from_secs(5)).await.unwrap_or_else(|_| reqwest::Client::new()).get(url).send().await.unwrap_err());
        // a port that was free a moment ago
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert_eq!(why(&format!("http://127.0.0.1:{port}/")).await, "dort antwortet nichts");
        assert_eq!(why("http://gibt-es-nicht.invalid/").await, "die Adresse ist unbekannt");
        assert_eq!(in_words("invalid peer certificate: UnknownIssuer".into(), None), "das Zertifikat wird nicht anerkannt");
        assert_eq!(in_words("something else".into(), None), "something else");
    }
}
