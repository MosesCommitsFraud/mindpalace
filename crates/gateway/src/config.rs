//! Settings from environment variables or a file. Nothing is preset: without an AI the gateway only syncs.

use anyhow::{Context, Result, bail};
use mindpalace_link::Reach;
use mindpalace_link::ai::AiServer;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Holds the key and the database.
    pub data: PathBuf,
    pub ai: AiServer,
    /// The model that turns speech into text; often on another port than the AI.
    pub dictation: AiServer,
    pub reach: Reach,
    pub relay: Option<String>,
    /// Whether invitations and removals are offered as MCP tools.
    pub admin_tools: bool,
    /// Bytes one person's entries and files may take together.
    pub storage_limit: u64,
}

const STORAGE_MB: u64 = 2048;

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
    storage_limit_mb: Option<u64>,
}

fn switch(name: &str, v: &str) -> Result<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "1" | "yes" => Ok(true),
        "off" | "false" | "0" | "no" => Ok(false),
        _ => bail!("{name} must be on or off, not \"{v}\""),
    }
}

impl Config {
    pub fn load(file: Option<&Path>) -> Result<Self> {
        let f = match file {
            Some(p) => toml::from_str(&std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?).with_context(|| format!("in {}", p.display()))?,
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
            _ => bail!("RELAY_URL must be an https:// address, or \"off\" for devices in the same network only"),
        };
        // usually the same machine, so one certificate for both
        let ca_cert = env("AI_CA_CERT").unwrap_or(f.ai_ca_cert);
        Ok(Self {
            data: env("GATEWAY_DATA").map(PathBuf::from).or(f.data).unwrap_or_else(|| "data".into()),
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
            admin_tools: env("GATEWAY_ADMIN_TOOLS").map(|v| switch("GATEWAY_ADMIN_TOOLS", &v)).transpose()?.or(f.admin_tools).unwrap_or(true),
            storage_limit: env("STORAGE_LIMIT_MB")
                .map(|v| v.parse().ok().filter(|n| *n > 0).with_context(|| format!("STORAGE_LIMIT_MB must be a number of megabytes, not \"{v}\"")))
                .transpose()?
                .or(f.storage_limit_mb)
                .unwrap_or(STORAGE_MB)
                .saturating_mul(1024 * 1024),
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
        let c = Config::from(f(), |k| (k == "AI_MODEL").then(|| "b".into())).unwrap();
        assert_eq!((c.ai.model.as_str(), c.has_ai(), c.reach, c.admin_tools), ("b", true, Reach::Public, true));
        assert!(!c.has_dictation() && Config::from(f(), |k| (k == "DICTATION_BASE_URL").then(|| "http://ki-server.example:8001/v1".into())).unwrap().has_dictation());
        assert_eq!(Config::from(f(), |k| (k == "RELAY_URL").then(|| "off".into())).unwrap().reach, Reach::Direct);
        let c = Config::from(f(), |k| (k == "AI_CA_CERT").then(|| "PEM".into())).unwrap();
        assert_eq!((c.ai.ca_cert.as_str(), c.dictation.ca_cert.as_str()), ("PEM", "PEM"));
        assert!(Config::from(f(), |k| (k == "RELAY_URL").then(|| "http://x".into())).is_err());
        assert!(Config::from(f(), |k| (k == "GATEWAY_ADMIN_TOOLS").then(|| "nö".into())).is_err());
        assert!(!Config::from(File::default(), |k| (k == "GATEWAY_ADMIN_TOOLS").then(|| "off".into())).unwrap().admin_tools);
        assert_eq!(Config::from(f(), |k| (k == "STORAGE_LIMIT_MB").then(|| "10".into())).unwrap().storage_limit, 10 * 1024 * 1024);
        assert!(Config::from(f(), |k| (k == "STORAGE_LIMIT_MB").then(|| "viel".into())).is_err());
        assert!(toml::from_str::<File>("ai_url = \"x\"").is_err());
        assert!(toml::from_str::<File>(include_str!("../gateway.example.toml")).is_ok());
    }
}
