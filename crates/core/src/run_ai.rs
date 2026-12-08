//! electron/ai.ts runAi: the active provider (Claude Code, Codex, local server), then the fallback provider.

use crate::local_model::{LocalRequest, run_local};
use crate::proc::{self, RunOptions};
use crate::model_catalog::Pick;
use crate::providers::{AI_TIMEOUT, AiOk, Task, parse_claude_output, run_claude_pick};
use crate::settings::Settings;
use serde_json::Value;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct AiResult {
    pub data: Value,
    pub provider: String,
    pub model: Option<String>,
    pub duration_ms: u128,
    /// Set when the fallback provider answered: the first provider's error.
    pub fallback_from: Option<(String, String)>,
}

pub fn provider_label(s: &Settings, id: &str) -> String {
    match id {
        "codex" => "Codex".into(),
        "local" => {
            let n = s.local_display_name();
            if n.is_empty() { "Lokales Modell".into() } else { n }
        }
        _ => "Claude Code".into(),
    }
}

fn extract_json(text: &str) -> Option<Value> {
    let t = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    serde_json::from_str(t).ok().or_else(|| {
        let (a, b) = (t.find('{')?, t.rfind('}')?);
        serde_json::from_str(&t[a..=b]).ok()
    })
}

/// ai.ts runCodex: `codex exec` with an output schema file; the answer is the last message file.
fn run_codex(s: &Settings, task: Task, prompt: &str, schema: &Value, pick: Option<&Pick>) -> Result<AiOk, String> {
    let bin = crate::provider_status::resolve_binary_full(s, "codex").ok_or("Codex wurde nicht gefunden. Bitte in den Einstellungen installieren.")?.path;
    let p = s.provider("codex");
    let quick = matches!(task, Task::Formulate | Task::Steps | Task::Chat | Task::Merge);
    let (model, effort) = if quick { (p.model_quick, p.effort_quick) } else { (p.model_default, p.effort_default) };
    let model = pick.map(|k| crate::model_catalog::clean_model(&k.model)).filter(|m| !m.is_empty()).unwrap_or(model);
    let effort = pick.map(|k| crate::model_catalog::effort_for("codex", &k.effort)).filter(|e| !e.is_empty()).unwrap_or(effort);
    let io = std::env::temp_dir().join("mindpalace-ai-io").join(crate::model::uid());
    std::fs::create_dir_all(&io).map_err(|e| e.to_string())?;
    let schema_file = io.join("schema.json");
    let out_file = io.join("last-message.txt");
    std::fs::write(&schema_file, schema.to_string()).map_err(|e| e.to_string())?;
    let cwd = std::env::temp_dir().join("mindpalace-ai");
    let _ = std::fs::create_dir_all(&cwd);
    let mut args: Vec<String> = vec![
        "exec".into(), "--skip-git-repo-check".into(), "--ephemeral".into(), "--sandbox".into(), "read-only".into(), "--color".into(), "never".into(),
        "--cd".into(), cwd.display().to_string(), "--output-schema".into(), schema_file.display().to_string(), "-o".into(), out_file.display().to_string(),
    ];
    let effort: String = effort.chars().filter(|c| c.is_ascii_alphabetic() || *c == '_' || *c == '-').collect();
    if !effort.is_empty() {
        args.extend(["-c".into(), format!("model_reasoning_effort=\"{effort}\"")]);
    }
    if !model.is_empty() {
        args.extend(["-m".into(), model.clone()]);
    }
    args.push("-".into());
    let started = Instant::now();
    let r = proc::run(&bin, &args, RunOptions { input: Some(prompt), cwd: Some(&cwd), env: crate::provider_status::cli_env("codex", s.codex_home()), timeout: AI_TIMEOUT });
    let last = std::fs::read_to_string(&out_file).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&io);
    if r.timed_out {
        return Err(format!("Codex hat nicht innerhalb von {} Sekunden geantwortet.", AI_TIMEOUT.as_secs()));
    }
    if let Some(e) = r.error {
        return Err(format!("Codex konnte nicht gestartet werden: {e}"));
    }
    if r.code != Some(0) || last.trim().is_empty() {
        let tail: String = r.stderr.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        return Err(format!("Codex ist fehlgeschlagen (Exit-Code {}){}", r.code.map(|c| c.to_string()).unwrap_or("?".into()), if tail.is_empty() { ".".into() } else { format!(": {tail}") }));
    }
    let data = extract_json(&last).ok_or("Codex lieferte kein gültiges JSON.")?;
    Ok(AiOk { data, model: (!model.is_empty()).then_some(model), duration: started.elapsed() })
}

fn run_on(s: &Settings, provider: &str, task: Task, prompt: &str, schema: &Value, model: Option<&str>, pick: Option<&Pick>) -> Result<AiOk, String> {
    if !s.provider(provider).enabled {
        return Err(format!("{} ist in den Einstellungen deaktiviert.", provider_label(s, provider)));
    }
    match provider {
        "local" => {
            let model = model.or(pick.map(|k| k.model.as_str()).filter(|m| !m.is_empty()));
            let effort = pick.map(|k| k.effort.as_str()).filter(|e| !e.is_empty());
            run_local(s, s.local_api_key(), &LocalRequest { task, prompt, schema, model, effort, timeout: None })
        }
        "codex" => run_codex(s, task, prompt, schema, pick),
        _ => {
            if crate::provider_status::resolve_binary_full(s, "claude").is_none() {
                return Err("Claude Code wurde nicht gefunden. Bitte in den Einstellungen installieren.".into());
            }
            let _ = parse_claude_output;
            run_claude_pick(s, task, prompt, schema, pick)
        }
    }
}

/// Runs a structured request on the active provider and falls back to the configured second provider.
pub fn run_ai(s: &Settings, task: Task, prompt: &str, schema: &Value) -> Result<AiResult, String> {
    run_ai_on(s, None, task, prompt, schema)
}

/// Like `run_ai`, on `provider` instead of the active one (chat model picker); falls back the same way.
pub fn run_ai_on(s: &Settings, provider: Option<&str>, task: Task, prompt: &str, schema: &Value) -> Result<AiResult, String> {
    run_ai_pick(s, provider, None, task, prompt, schema)
}

/// Like `run_ai_on`, with the chat's model and level for `provider` (the fallback keeps its own settings).
pub fn run_ai_pick(s: &Settings, provider: Option<&str>, pick: Option<&Pick>, task: Task, prompt: &str, schema: &Value) -> Result<AiResult, String> {
    let provider = provider.map(str::to_string).unwrap_or_else(|| s.active_provider().to_string());
    let wrap = |p: &str, ok: AiOk, fb: Option<(String, String)>| AiResult { data: ok.data, provider: p.into(), model: ok.model, duration_ms: ok.duration.as_millis(), fallback_from: fb };
    let first = run_on(s, &provider, task, prompt, schema, None, pick);
    match first {
        Ok(ok) => Ok(wrap(&provider, ok, None)),
        Err(e1) => {
            let Some(fb) = s.fallback_provider().filter(|f| *f != provider) else { return Err(e1) };
            let model = (!s.fallback_model().is_empty()).then(|| s.fallback_model().to_string());
            match run_on(s, &fb, task, prompt, schema, model.as_deref(), None) {
                Ok(ok) => Ok(wrap(&fb, ok, Some((provider, e1)))),
                Err(e2) => Err(format!("{e1}\n\nAusweichen auf {} ist ebenfalls fehlgeschlagen: {e2}", provider_label(s, &fb))),
            }
        }
    }
}
