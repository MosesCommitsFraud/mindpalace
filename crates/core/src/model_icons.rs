//! Brand icon key for a local model, found without a mapping table (port of src/shared/modelIcons.ts, itself a
//! port of Talos' model_icons.py). Order: model name (and "org/" prefix) → vLLM's served `root` path → the
//! Hugging Face organisation → the endpoint's host for hosted APIs. A key counts when the icon set has it.

use std::collections::BTreeSet;

/// Alphabetic word stems of a model name or path: "/models/Qwen4-35B-A3B-NVFP4" → qwen, nvfp.
pub fn name_keys(text: &str) -> Vec<String> {
    let base = text.trim().trim_end_matches('/').rsplit('/').next().unwrap_or("").to_lowercase();
    let mut out: Vec<String> = vec![];
    for token in base.split(|c: char| !c.is_ascii_alphanumeric()) {
        let stem: String = token.chars().take_while(|c| c.is_ascii_lowercase()).collect();
        if stem.len() >= 2 && !out.contains(&stem) {
            out.push(stem);
        }
    }
    out
}

/// "deepseek-ai" → deepseek-ai, deepseekai, deepseek; "meta-llama" → meta-llama, metallama, meta.
pub fn org_keys(org: &str) -> Vec<String> {
    let o = org.trim().to_lowercase();
    if o.is_empty() {
        return vec![];
    }
    let mut out = vec![o.clone(), o.replace(['-', '_'], "")];
    for suffix in ["-ai", "ai", "-org", "-labs", "labs", "-inc", "-research"] {
        if o.ends_with(suffix) && o.len() > suffix.len() + 1 {
            out.push(o[..o.len() - suffix.len()].trim_end_matches(['-', '_']).to_string());
        }
    }
    out.push(o.split(['-', '_', '.']).next().unwrap_or("").to_string());
    let mut seen = BTreeSet::new();
    out.into_iter().filter(|k| !k.is_empty() && seen.insert(k.clone())).collect()
}

/// "https://api.anthropic.com/v1" → anthropic. Self-hosted endpoints (IPs, single labels) carry no brand.
pub fn host_keys(base_url: &str) -> Vec<String> {
    let rest = base_url.split("://").nth(1).unwrap_or("");
    let host = rest.split(['/', ':', '?', '#']).next().unwrap_or("").to_lowercase();
    let parts: Vec<&str> = host.split('.').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 || parts[parts.len() - 1].chars().all(|c| c.is_ascii_digit()) {
        return vec![];
    }
    vec![parts[parts.len() - 2].to_string()]
}

/// An "org/model" id (OpenRouter style) carries its publisher.
pub fn model_org_prefix(model: &str) -> &str {
    if model.contains('/') && !model.starts_with('/') { model.split('/').next().unwrap_or("") } else { "" }
}

/// Keys to try without the network: model name, its org prefix, vLLM's root path.
pub fn local_icon_key(available: &BTreeSet<String>, model: &str, root: Option<&str>) -> Option<String> {
    name_keys(model)
        .into_iter()
        .chain(org_keys(model_org_prefix(model)))
        .chain(root.map(name_keys).unwrap_or_default())
        .find(|k| available.contains(k))
}

pub fn pick_icon_key(available: &BTreeSet<String>, model: &str, root: Option<&str>, org: Option<&str>, base_url: Option<&str>) -> Option<String> {
    local_icon_key(available, model, root).or_else(|| {
        org.map(org_keys).unwrap_or_default().into_iter().chain(base_url.map(host_keys).unwrap_or_default()).find(|k| available.contains(k))
    })
}

/// The model family's display name from a model id or path ("qwen4-35b-a3b" → "Qwen", "gpt-oss-20b" → "GPT-OSS"),
/// for labels like "Mit Qwen zusammenfassen". None for unknown families.
pub fn family_name(model: &str) -> Option<&'static str> {
    let base = model.trim().trim_end_matches('/').rsplit('/').next().unwrap_or("").to_lowercase();
    const FAMILIES: [(&str, &str); 14] = [
        ("gpt-oss", "GPT-OSS"),
        ("deepseek", "DeepSeek"),
        ("qwen", "Qwen"),
        ("qwq", "Qwen"),
        ("llama", "Llama"),
        ("gemma", "Gemma"),
        ("mistral", "Mistral"),
        ("mixtral", "Mixtral"),
        ("ministral", "Mistral"),
        ("phi", "Phi"),
        ("granite", "Granite"),
        ("glm", "GLM"),
        ("kimi", "Kimi"),
        ("nemotron", "Nemotron"),
    ];
    {
        let keys = name_keys(&base);
        FAMILIES.iter().find(|(k, _)| base.starts_with(k) || keys.iter().any(|s| s == k)).map(|(_, n)| *n)
    }
}

#[cfg(test)]
mod family_tests {
    #[test]
    fn family_names() {
        assert_eq!(super::family_name("qwen4-35b-a3b"), Some("Qwen"));
        assert_eq!(super::family_name("/models/Meta-Llama-3.1-8B"), Some("Llama"));
        assert_eq!(super::family_name("llama-3.1-8b-instruct"), Some("Llama"));
        assert_eq!(super::family_name("openai/gpt-oss-20b"), Some("GPT-OSS"));
        assert_eq!(super::family_name("DeepSeek-R1"), Some("DeepSeek"));
        assert_eq!(super::family_name("mystery-7b"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_like_the_typescript_version() {
        assert_eq!(name_keys("/models/Qwen4-35B-A3B-NVFP4"), vec!["qwen", "nvfp"]);
        assert_eq!(org_keys("deepseek-ai"), vec!["deepseek-ai", "deepseekai", "deepseek"]);
        assert_eq!(org_keys("meta-llama"), vec!["meta-llama", "metallama", "meta"]);
        assert_eq!(host_keys("https://api.anthropic.com/v1"), vec!["anthropic"]);
        assert!(host_keys("http://192.168.10.91:8000/v1").is_empty());
        let available: BTreeSet<String> = ["qwen", "deepseek"].map(String::from).into();
        assert_eq!(local_icon_key(&available, "qwen4-35b-a3b", None).as_deref(), Some("qwen"));
        assert_eq!(pick_icon_key(&available, "x", None, Some("deepseek-ai"), None).as_deref(), Some("deepseek"));
    }
}

/// "qwen" → "Qwen", "deepseek" → "DeepSeek" for the settings hint; plain capitalisation otherwise.
pub fn icon_key_label(key: &str) -> String {
    let known = [
        ("deepseek", "DeepSeek"), ("openai", "OpenAI"), ("lmstudio", "LM Studio"), ("huggingface", "Hugging Face"), ("meta", "Meta"),
        ("zhipu", "Zhipu"), ("chatglm", "ChatGLM"), ("ollama", "Ollama"), ("nvidia", "NVIDIA"), ("ibm", "IBM"), ("xai", "xAI"),
    ];
    if let Some((_, l)) = known.iter().find(|(k, _)| *k == key) {
        return l.to_string();
    }
    let mut c = key.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
