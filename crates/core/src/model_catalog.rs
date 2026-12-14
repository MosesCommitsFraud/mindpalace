//! shared/modelCatalog.ts: the concrete models per provider for the chat model picker, their reasoning levels
//! (incl. Ultracode / Ultrathink) and how a picked level reaches the CLI (electron/helpers.ts claudeInvocation).

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogOption {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    /// Not a CLI value: the keyword goes into the prompt (Ultrathink).
    #[serde(default)]
    pub prompt_injected: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogModel {
    pub provider: String,
    pub slug: String,
    pub name: String,
    /// "current" | "legacy"
    pub status: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub efforts: Vec<CatalogOption>,
    #[serde(default)]
    pub fast_mode: bool,
    /// Level → value passed to --effort (None = no flag); Ultracode maps to xhigh plus settings.ultracode.
    #[serde(default)]
    pub effort_map: Option<BTreeMap<String, Option<String>>>,
}

impl CatalogModel {
    pub fn legacy(&self) -> bool {
        self.status == "legacy"
    }
    pub fn default_effort(&self) -> Option<&CatalogOption> {
        self.efforts.iter().find(|e| e.is_default)
    }
}

pub fn catalog() -> &'static [CatalogModel] {
    static C: OnceLock<Vec<CatalogModel>> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("model_catalog.json")).expect("model_catalog.json"))
}

/// The catalog's models of one provider ("claude" | "codex"), current first as listed.
pub fn catalog_models(provider: &str) -> Vec<&'static CatalogModel> {
    catalog().iter().filter(|m| m.provider == provider).collect()
}

/// Finds a model by slug or alias ("opus", "sonnet", "haiku" resolve to the current ones).
pub fn find(provider: &str, id_or_alias: &str) -> Option<&'static CatalogModel> {
    let v = id_or_alias.trim_end_matches("[1m]").to_lowercase();
    if v.is_empty() {
        return None;
    }
    catalog().iter().find(|m| m.provider == provider && (m.slug == v || m.aliases.iter().any(|a| *a == v)))
}

/// A local server's model as a catalog entry: levels as measured (lib/providers.ts localCatalogModel).
pub fn local_model(slug: &str, efforts: &[String], default: Option<&str>) -> CatalogModel {
    CatalogModel {
        provider: "local".into(),
        slug: slug.into(),
        name: slug.into(),
        status: "current".into(),
        aliases: vec![],
        efforts: efforts.iter().map(|id| CatalogOption { id: id.clone(), label: effort_label(id).into(), description: None, is_default: Some(id.as_str()) == default, prompt_injected: false }).collect(),
        fast_mode: false,
        effort_map: None,
    }
}

/// German name of a reasoning level.
pub fn effort_label(id: &str) -> &str {
    match id {
        "minimal" => "Minimal",
        "low" => tr!("Niedrig", "Low"),
        "medium" => tr!("Mittel", "Medium"),
        "high" => tr!("Hoch", "High"),
        "xhigh" => tr!("Sehr hoch", "Very high"),
        "max" => tr!("Maximal", "Maximum"),
        "ultracode" => "Ultracode",
        "ultrathink" => "Ultrathink",
        other => other,
    }
}

/// helpers.ts effortFor: a level the CLI accepts; "max" is "xhigh" for Codex.
pub fn effort_for(provider: &str, level: &str) -> String {
    match level {
        "low" | "medium" | "high" | "xhigh" => level.into(),
        "max" => if provider == "codex" { "xhigh".into() } else { "max".into() },
        _ => String::new(),
    }
}

/// The model and level a chat picked (chat.ts ChatSelection); empty = the provider's configured value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pick {
    pub model: String,
    pub effort: String,
}

/// How a pick reaches `claude -p` (helpers.ts ClaudeInvocation).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClaudeInvocation {
    pub model: String,
    pub effort: String,
    /// JSON for --settings ("" = none).
    pub settings: String,
    /// Prepended to the prompt (Ultrathink).
    pub prompt_prefix: String,
}

/// helpers.ts claudeInvocation (without fast mode / context window / thinking switch).
pub fn claude_invocation(level: &str, model: &str, fallback_effort: &str) -> ClaudeInvocation {
    let cat = find("claude", model);
    let known = match cat {
        Some(c) => c.efforts.iter().any(|e| e.id == level),
        None => !effort_for("claude", level).is_empty(),
    };
    let mut effort = fallback_effort.to_string();
    let mut prompt_prefix = String::new();
    let mut settings = String::new();
    if !level.is_empty() && known {
        let option = cat.and_then(|c| c.efforts.iter().find(|e| e.id == level));
        effort = match cat.and_then(|c| c.effort_map.as_ref()).and_then(|m| m.get(level)) {
            Some(mapped) => mapped.clone().unwrap_or_default(),
            None => level.to_string(),
        };
        if option.is_some_and(|o| o.prompt_injected) {
            prompt_prefix = format!("{level}\n\n");
        }
        if level == "ultracode" {
            settings = r#"{"ultracode":true}"#.into();
        }
    }
    let effort = effort.chars().filter(|c| c.is_ascii_alphabetic() || *c == '_' || *c == '-').collect();
    ClaudeInvocation { model: model.to_string(), effort, settings, prompt_prefix }
}

/// ai.ts modelOverride: only plain model ids reach the CLI arguments.
pub fn clean_model(m: &str) -> String {
    m.chars().filter(|c| c.is_alphanumeric() || "_.:/@-".contains(*c)).take(120).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_parses_and_resolves_aliases() {
        assert!(catalog().len() > 10);
        assert_eq!(find("claude", "opus").unwrap().slug, "claude-opus-5-5");
        assert_eq!(find("claude", "claude-opus-5-5[1m]").unwrap().name, "Claude Opus 5.5");
        assert!(find("codex", "opus").is_none());
        assert!(catalog_models("codex").iter().all(|m| m.provider == "codex"));
        assert_eq!(find("claude", "sonnet").unwrap().default_effort().unwrap().id, "high");
    }

    #[test]
    fn invocation_maps_levels() {
        let u = claude_invocation("ultrathink", "claude-opus-5-5", "medium");
        assert_eq!((u.effort.as_str(), u.prompt_prefix.as_str()), ("", "ultrathink\n\n"));
        let c = claude_invocation("ultracode", "opus", "");
        assert_eq!((c.effort.as_str(), c.settings.as_str()), ("xhigh", r#"{"ultracode":true}"#));
        assert_eq!(claude_invocation("high", "opus", "low").effort, "high");
        // unknown level keeps the configured one
        assert_eq!(claude_invocation("bogus", "opus", "low").effort, "low");
        assert_eq!(claude_invocation("", "", "medium").effort, "medium");
        assert_eq!(effort_for("codex", "max"), "xhigh");
        assert_eq!(clean_model("gpt-5.5; rm"), "gpt-5.5rm");
    }

    #[test]
    fn local_levels_become_options() {
        let m = local_model("qwen", &["low".into(), "high".into()], Some("high"));
        assert_eq!(m.efforts.len(), 2);
        assert_eq!(m.default_effort().unwrap().label, "Hoch");
    }
}
