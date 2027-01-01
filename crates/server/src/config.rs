//! Settings from environment variables or a file. Nothing is preset: without an AI the receipts are filled in by hand.

use crate::backup::{Kind, Target};
use anyhow::{Context, Result, bail};
use groschen_link::Reach;
use groschen_link::ai::AiServer;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Holds the key, the database and the originals.
    pub data: PathBuf,
    pub ai: AiServer,
    /// The model that turns speech into text; often on another port than the AI.
    pub dictation: AiServer,
    pub reach: Reach,
    pub relay: Option<String>,
    /// Whether the administration page and its tools are offered over MCP.
    pub admin_tools: bool,
    /// Receipts the AI reads at the same time.
    pub reading_at_once: usize,
    /// Whether to fetch the exchange rates of the European Central Bank once a day.
    pub exchange_rates: bool,
    /// Where to back up, unless the administration page says otherwise.
    pub backup: Option<Target>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct File {
    data: Option<PathBuf>,
    ai_base_url: String,
    ai_model: String,
    ai_api_key: String,
    ai_schema_in_prompt: Option<bool>,
    ai_ca_cert: String,
    dictation_base_url: String,
    dictation_model: String,
    dictation_api_key: String,
    relay_url: String,
    admin_tools: Option<bool>,
    reading_at_once: Option<usize>,
    exchange_rates: Option<bool>,
    backup: Option<Target>,
}

fn switch(name: &str, v: &str) -> Result<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "1" | "yes" => Ok(true),
        "off" | "false" | "0" | "no" => Ok(false),
        _ => bail!("{name} muss on oder off sein, nicht „{v}“"),
    }
}

impl Config {
    pub fn load(file: Option<&Path>) -> Result<Self> {
        let f = match file {
            Some(p) => toml::from_str(&std::fs::read_to_string(p).with_context(|| format!("{} lesen", p.display()))?).with_context(|| format!("in {}", p.display()))?,
            None => File::default(),
        };
        Self::from(f, |k| std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()))
    }

    /// The environment wins over the file.
    fn from(f: File, env: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let relay = env("RELAY_URL").unwrap_or(f.relay_url);
        let (reach, relay) = match relay.trim() {
            "" => (Reach::Public, None),
            "off" => (Reach::Direct, None),
            url if url.starts_with("https://") => (Reach::OwnRelay, Some(url.to_string())),
            _ => bail!("RELAY_URL muss mit https:// beginnen oder „off“ sein (nur Geräte im selben Netz)"),
        };
        // usually the same machine, so one certificate for both
        let ca_cert = env("AI_CA_CERT").unwrap_or(f.ai_ca_cert);
        let backup = match env("BACKUP_URL") {
            None => f.backup,
            Some(url) => {
                let of = |k: &str| env(k).unwrap_or_default();
                let kind = match of("BACKUP_KIND").as_str() {
                    "" | "webdav" => Kind::Webdav,
                    "s3" => Kind::S3,
                    k => bail!("BACKUP_KIND muss webdav oder s3 sein, nicht „{k}“"),
                };
                Some(Target { kind, url, bucket: of("BACKUP_BUCKET"), region: of("BACKUP_REGION"), folder: of("BACKUP_FOLDER"), user: of("BACKUP_USER"), secret: of("BACKUP_SECRET") })
            }
        };
        if let Some(t) = &backup {
            t.check().context("Sicherungsziel")?;
        }
        Ok(Self {
            backup,
            data: env("GROSCHEN_DATA").map(PathBuf::from).or(f.data).unwrap_or_else(|| "data".into()),
            ai: AiServer {
                base_url: env("AI_BASE_URL").unwrap_or(f.ai_base_url),
                api_key: env("AI_API_KEY").unwrap_or(f.ai_api_key),
                model: env("AI_MODEL").unwrap_or(f.ai_model),
                schema_in_prompt: env("AI_SCHEMA_IN_PROMPT").map(|v| switch("AI_SCHEMA_IN_PROMPT", &v)).transpose()?.or(f.ai_schema_in_prompt).unwrap_or(false),
                ca_cert: ca_cert.clone(),
            },
            dictation: AiServer {
                base_url: env("DICTATION_BASE_URL").unwrap_or(f.dictation_base_url),
                api_key: env("DICTATION_API_KEY").unwrap_or(f.dictation_api_key),
                model: env("DICTATION_MODEL").unwrap_or(f.dictation_model),
                schema_in_prompt: false,
                ca_cert,
            },
            reach,
            relay,
            admin_tools: env("GROSCHEN_ADMIN_TOOLS").map(|v| switch("GROSCHEN_ADMIN_TOOLS", &v)).transpose()?.or(f.admin_tools).unwrap_or(true),
            exchange_rates: env("EXCHANGE_RATES").map(|v| switch("EXCHANGE_RATES", &v)).transpose()?.or(f.exchange_rates).unwrap_or(true),
            reading_at_once: env("READING_AT_ONCE")
                .map(|v| v.parse().with_context(|| format!("READING_AT_ONCE muss eine Zahl sein, nicht „{v}“")))
                .transpose()?
                .or(f.reading_at_once)
                .unwrap_or(1)
                .clamp(1, 16),
        })
    }

    pub fn has_ai(&self) -> bool {
        !self.ai.base_url.is_empty()
    }

    pub fn has_dictation(&self) -> bool {
        !self.dictation.base_url.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_wins_and_mistakes_are_named() {
        let f = || toml::from_str::<File>("ai_base_url = \"http://ki-server.example:8000/v1\"\nai_model = \"a\"").unwrap();
        let with = |k: &'static str, v: &'static str| Config::from(f(), move |x| (x == k).then(|| v.into()));
        let c = with("AI_MODEL", "b").unwrap();
        assert_eq!((c.ai.model.as_str(), c.has_ai(), c.has_dictation(), c.reach, c.admin_tools, c.reading_at_once), ("b", true, false, Reach::Public, true, 1));
        assert_eq!(with("RELAY_URL", "off").unwrap().reach, Reach::Direct);
        let c = with("AI_CA_CERT", "PEM").unwrap();
        assert_eq!((c.ai.ca_cert.as_str(), c.dictation.ca_cert.as_str()), ("PEM", "PEM"));
        assert!(with("RELAY_URL", "http://x").is_err() && with("GROSCHEN_ADMIN_TOOLS", "nö").is_err() && with("READING_AT_ONCE", "viele").is_err());
        assert!(!with("GROSCHEN_ADMIN_TOOLS", "off").unwrap().admin_tools);
        assert!(toml::from_str::<File>("ai_url = \"x\"").is_err());
        assert!(toml::from_str::<File>(include_str!("../groschen.example.toml")).is_ok());
    }
}
