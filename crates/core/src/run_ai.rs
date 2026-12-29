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
        "gateway" => tr!("Team-KI", "Team AI").into(),
        "local" => {
            let n = s.local_display_name();
            if n.is_empty() { tr!("Lokales Modell", "Local model").into() } else { n }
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
    let bin = crate::provider_status::resolve_binary_full(s, "codex").ok_or(tr!("Codex wurde nicht gefunden. Bitte in den Einstellungen installieren.", "Codex was not found. Please install it under Settings."))?.path;
    let p = s.provider("codex");
    let quick = matches!(task, Task::Formulate | Task::Steps | Task::Chat | Task::Merge);
    let (model, effort) = if quick { (p.model_quick, p.effort_quick) } else { (p.model_default, p.effort_default) };
    let model = pick.map(|k| crate::model_catalog::clean_model(&k.model)).filter(|m| !m.is_empty()).unwrap_or(model);
    let effort = pick.map(|k| crate::model_catalog::effort_for("codex", &k.effort)).filter(|e| !e.is_empty()).unwrap_or(effort);
    let io = crate::providers::work_dir()?;
    let schema_file = io.path().join("schema.json");
    let out_file = io.path().join("last-message.txt");
    std::fs::write(&schema_file, schema.to_string()).map_err(|e| e.to_string())?;
    let cwd = io.path().join("work");
    std::fs::create_dir(&cwd).map_err(|e| e.to_string())?;
    let mut args = vec![String::from("exec")];
    args.extend(crate::providers::cli_policy().codex);
    args.extend([
        "--color".into(), "never".into(), "--cd".into(), cwd.display().to_string(),
        "--output-schema".into(), schema_file.display().to_string(), "-o".into(), out_file.display().to_string(),
    ]);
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
    if r.timed_out {
        return Err(trf!("Codex hat nicht innerhalb von {} Sekunden geantwortet.", "Codex did not respond within {} seconds.", AI_TIMEOUT.as_secs()));
    }
    if let Some(e) = r.error {
        return Err(trf!("Codex konnte nicht gestartet werden: {e}", "Codex could not be started: {e}"));
    }
    if r.code != Some(0) || last.trim().is_empty() {
        let tail: String = r.stderr.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        return Err(trf!("Codex ist fehlgeschlagen (Exit-Code {}){}", "Codex failed (exit code {}){}", r.code.map(|c| c.to_string()).unwrap_or("?".into()), if tail.is_empty() { ".".into() } else { format!(": {tail}") }));
    }
    let data = extract_json(&last).ok_or(tr!("Codex lieferte kein gültiges JSON.", "Codex did not return valid JSON."))?;
    Ok(AiOk { data, model: (!model.is_empty()).then_some(model), duration: started.elapsed() })
}

fn run_on(s: &Settings, provider: &str, task: Task, prompt: &str, schema: &Value, model: Option<&str>, pick: Option<&Pick>) -> Result<AiOk, String> {
    if !s.provider(provider).enabled {
        return Err(trf!("{} ist in den Einstellungen deaktiviert.", "{} is turned off in Settings.", provider_label(s, provider)));
    }
    match provider {
        "local" => {
            let model = model.or(pick.map(|k| k.model.as_str()).filter(|m| !m.is_empty()));
            let effort = pick.map(|k| k.effort.as_str()).filter(|e| !e.is_empty());
            run_local(s, s.local_api_key(), &LocalRequest { task, prompt, schema, model, effort, timeout: None })
        }
        "codex" => run_codex(s, task, prompt, schema, pick),
        "gateway" => {
            let model = model.or(pick.map(|k| k.model.as_str())).filter(|m| !m.is_empty()).unwrap_or(s.str_value("/providers/gateway/model"));
            let started = Instant::now();
            let (data, model) = crate::devices::ask_ai(task.name(), prompt, schema, Some(model).filter(|m| !m.is_empty()))?;
            Ok(AiOk { data, model, duration: started.elapsed() })
        }
        _ => {
            if crate::provider_status::resolve_binary_full(s, "claude").is_none() {
                return Err(tr!("Claude Code wurde nicht gefunden. Bitte in den Einstellungen installieren.", "Claude Code was not found. Please install it under Settings.").into());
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
                Err(e2) => Err(trf!("{e1}\n\nAusweichen auf {} ist ebenfalls fehlgeschlagen: {e2}", "{e1}\n\nFalling back to {} failed as well: {e2}", provider_label(s, &fb))),
            }
        }
    }
}
