//! Token and cost history from local transcripts (Claude Code + Codex), ported from the Electron
//! app's electron/usageFormats.ts, usagePricing.ts, usageAggregation.ts and usageHistory.ts
//! (which come from DevBench's usage service).
//!
//! Pipeline: walk `~/.claude/projects` and `$CODEX_HOME/sessions` -> keep `.jsonl` files modified
//! since the window start - 36 h -> parse them line by line (cached by size + mtime) -> per-file
//! dedupe -> [`Aggregator`] (cross-file dedupe, pricing, buckets per period/provider/model) ->
//! [`UsageReport`] with the totals the Nutzung page shows.
//!
//! Dropped against Electron: zstd transcripts, incremental resume of appended files, the disk cache,
//! the online refresh of the rate table (the bundled LiteLLM snapshot is used) and Codex's
//! bridging of unreported requests across rewound snapshots.

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone, Timelike};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/* ------------------------------------------------------------------ */
/* Records                                                             */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Provider {
    Codex,
    Claude,
}

impl Provider {
    /// Electron's PROVIDER_ORDER.
    pub const ALL: [Provider; 2] = [Provider::Codex, Provider::Claude];
    pub fn id(self) -> &'static str {
        match self {
            Provider::Codex => "codex",
            Provider::Claude => "claude",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Provider::Codex => "Codex",
            Provider::Claude => "Claude Code",
        }
    }
    pub fn index(self) -> usize {
        match self {
            Provider::Codex => 0,
            Provider::Claude => 1,
        }
    }
    pub fn from_id(id: &str) -> Option<Provider> {
        match id {
            "codex" => Some(Provider::Codex),
            "claude" => Some(Provider::Claude),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Speed {
    #[default]
    Standard,
    Fast,
    Ultrafast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub uncached_input: u64,
    pub cached_input: u64,
    pub cache_creation: u64,
    pub output: u64,
    /// Subset of `output`; never added again.
    pub reasoning: u64,
}

impl Totals {
    pub fn total(&self) -> u64 {
        self.uncached_input + self.cached_input + self.cache_creation + self.output
    }
    fn prompt(&self) -> u64 {
        self.uncached_input + self.cached_input + self.cache_creation
    }
    fn add(&mut self, o: &Totals) {
        self.uncached_input += o.uncached_input;
        self.cached_input += o.cached_input;
        self.cache_creation += o.cache_creation;
        self.output += o.output;
        self.reasoning += o.reasoning;
    }
    fn max(&self, o: &Totals) -> Totals {
        Totals {
            uncached_input: self.uncached_input.max(o.uncached_input),
            cached_input: self.cached_input.max(o.cached_input),
            cache_creation: self.cache_creation.max(o.cache_creation),
            output: self.output.max(o.output),
            reasoning: self.reasoning.max(o.reasoning),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsageRecord {
    pub provider: Provider,
    pub timestamp_ms: i64,
    pub model: String,
    pub session_id: String,
    pub totals: Totals,
    /// The part of `totals.cache_creation` written with a 1-hour TTL.
    pub cache_creation_1h: u64,
    pub reported_cost_usd: Option<f64>,
    pub speed: Speed,
    pub dedupe_key: Option<String>,
}

fn token_count(v: Option<&Value>) -> u64 {
    match v.and_then(Value::as_f64) {
        Some(n) if n.is_finite() && n > 0. => n.trunc() as u64,
        _ => 0,
    }
}

fn parse_timestamp_ms(v: Option<&Value>) -> Option<i64> {
    let s = v?.as_str()?;
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp_millis())
}

fn s<'a>(m: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    m.get(k).and_then(Value::as_str)
}

/* ------------------------------------------------------------------ */
/* Claude Code (~/.claude/projects/**/*.jsonl)                         */
/* ------------------------------------------------------------------ */

/// Claude Code uses this model for local placeholders that never reached the API.
pub const CLAUDE_SYNTHETIC_MODEL: &str = "<synthetic>";

fn cache_creation_1h(usage: &Map<String, Value>) -> u64 {
    usage.get("cache_creation").and_then(Value::as_object).map(|o| token_count(o.get("ephemeral_1h_input_tokens"))).unwrap_or(0)
}

/// One transcript line. Claude repeats a message's key for each content block; callers merge copies.
pub fn parse_claude_line(line: &str) -> Vec<UsageRecord> {
    let Ok(Value::Object(record)) = serde_json::from_str::<Value>(line) else { return vec![] };
    if s(&record, "type") != Some("assistant") {
        return vec![];
    }
    let Some(message) = record.get("message").and_then(Value::as_object) else { return vec![] };
    let Some(usage) = message.get("usage").and_then(Value::as_object) else { return vec![] };
    let Some(timestamp_ms) = parse_timestamp_ms(record.get("timestamp")) else { return vec![] };
    let model = s(message, "model").unwrap_or("");
    if model.is_empty() || model == CLAUDE_SYNTHETIC_MODEL {
        return vec![];
    }
    let message_id = s(message, "id");
    let request_id = s(&record, "requestId");
    let dedupe_key = if message_id.is_none() && request_id.is_none() {
        None
    } else {
        Some(format!("{}:{}", message_id.unwrap_or(""), request_id.unwrap_or("")))
    };
    let speed = if s(usage, "speed") == Some("fast") { Speed::Fast } else { Speed::Standard };
    let session_id = s(&record, "sessionId").unwrap_or("").to_string();
    let executor = UsageRecord {
        provider: Provider::Claude,
        timestamp_ms,
        model: model.to_string(),
        session_id: session_id.clone(),
        totals: Totals {
            uncached_input: token_count(usage.get("input_tokens")),
            cached_input: token_count(usage.get("cache_read_input_tokens")),
            cache_creation: token_count(usage.get("cache_creation_input_tokens")),
            output: token_count(usage.get("output_tokens")),
            // Anthropic folds thinking tokens into output.
            reasoning: 0,
        },
        cache_creation_1h: cache_creation_1h(usage),
        reported_cost_usd: record.get("costUSD").and_then(Value::as_f64).filter(|c| c.is_finite()),
        speed,
        dedupe_key: dedupe_key.clone(),
    };
    let mut out = vec![executor];
    // Advisor calls run on another model and appear only in `iterations`.
    if let Some(iterations) = usage.get("iterations").and_then(Value::as_array) {
        for (i, it) in iterations.iter().enumerate() {
            let Some(adv) = it.as_object() else { continue };
            if s(adv, "type") != Some("advisor_message") {
                continue;
            }
            let m = s(adv, "model").unwrap_or("");
            if m.is_empty() || m == CLAUDE_SYNTHETIC_MODEL {
                continue;
            }
            out.push(UsageRecord {
                provider: Provider::Claude,
                timestamp_ms,
                model: m.to_string(),
                session_id: session_id.clone(),
                totals: Totals {
                    uncached_input: token_count(adv.get("input_tokens")),
                    cached_input: token_count(adv.get("cache_read_input_tokens")),
                    cache_creation: token_count(adv.get("cache_creation_input_tokens")),
                    output: token_count(adv.get("output_tokens")),
                    reasoning: 0,
                },
                cache_creation_1h: cache_creation_1h(adv),
                reported_cost_usd: None,
                speed,
                dedupe_key: dedupe_key.as_ref().map(|k| format!("{k}:advisor:{i}")),
            });
        }
    }
    out
}

/* ------------------------------------------------------------------ */
/* Codex ($CODEX_HOME/sessions/**/*.jsonl)                             */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct CodexUsage {
    input: u64,
    cached: u64,
    cache_write: u64,
    output: u64,
    reasoning: u64,
    total: u64,
}

impl CodexUsage {
    fn fields(&self) -> [u64; 6] {
        [self.input, self.cached, self.cache_write, self.output, self.reasoning, self.total]
    }
    fn from_fields(f: [i128; 6]) -> Option<CodexUsage> {
        if f.iter().any(|v| *v < 0) {
            return None;
        }
        let u = CodexUsage { input: f[0] as u64, cached: f[1] as u64, cache_write: f[2] as u64, output: f[3] as u64, reasoning: f[4] as u64, total: f[5] as u64 };
        u.valid().then_some(u)
    }
    fn valid(&self) -> bool {
        self.cached + self.cache_write <= self.input && self.reasoning <= self.output && self.total >= self.input + self.output
    }
}

fn int_field(o: &Map<String, Value>, k: &str, default: Option<u64>) -> Option<u64> {
    match o.get(k) {
        None => default,
        Some(v) => v.as_u64(),
    }
}

fn read_codex_usage(v: Option<&Value>) -> Option<CodexUsage> {
    let o = v?.as_object()?;
    let input = o.get("input_tokens")?.as_u64()?;
    let output = o.get("output_tokens")?.as_u64()?;
    let u = CodexUsage {
        input,
        cached: int_field(o, "cached_input_tokens", Some(0))?,
        cache_write: int_field(o, "cache_write_input_tokens", Some(0))?,
        output,
        reasoning: int_field(o, "reasoning_output_tokens", Some(0))?,
        total: int_field(o, "total_tokens", Some(input + output))?,
    };
    u.valid().then_some(u)
}

/// Codex `token_count` events carry no model or tier: both are carried forward from earlier lines.
#[derive(Debug, Clone, Default)]
pub struct CodexState {
    model: String,
    speed: Speed,
    session_id: String,
    last_signature: Option<CodexUsage>,
    last_cumulative: Option<CodexUsage>,
    ledger_active: bool,
    saw_session_meta: bool,
    suppressing_fork_copies: bool,
    fork_copy_anchor_ms: i64,
    /// Timestamps of malformed or inconsistent usage records.
    pub malformed: Vec<i64>,
}

/// Forks copy and restamp parent history in a burst; genuine child usage follows a model turn.
const FORK_COPY_MAX_GAP_MS: i64 = 1000;

fn is_forked_session_meta(p: &Map<String, Value>) -> bool {
    if p.get("forked_from_id").is_some_and(Value::is_string) {
        return true;
    }
    p.get("source")
        .and_then(|v| v.get("subagent"))
        .and_then(|v| v.get("thread_spawn"))
        .and_then(|v| v.get("parent_thread_id"))
        .is_some_and(Value::is_string)
}

fn is_fork_copy(st: &mut CodexState, ts: i64) -> bool {
    if !st.suppressing_fork_copies {
        return false;
    }
    if ts - st.fork_copy_anchor_ms < FORK_COPY_MAX_GAP_MS {
        st.fork_copy_anchor_ms = ts;
        return true;
    }
    st.suppressing_fork_copies = false;
    st.last_signature = None;
    false
}

fn advance(prev: Option<CodexUsage>, last: &CodexUsage) -> Option<CodexUsage> {
    let p = prev.unwrap_or_default().fields();
    let l = last.fields();
    CodexUsage::from_fields(std::array::from_fn(|i| p[i] as i128 + l[i] as i128))
}

fn codex_speed(tier: Option<&str>) -> Speed {
    match tier {
        Some("priority") | Some("fast") => Speed::Fast,
        Some("ultrafast") => Speed::Ultrafast,
        _ => Speed::Standard,
    }
}

fn codex_record(st: &CodexState, u: &CodexUsage, ts: i64, dedupe_key: Option<String>) -> UsageRecord {
    UsageRecord {
        provider: Provider::Codex,
        timestamp_ms: ts,
        model: st.model.clone(),
        session_id: st.session_id.clone(),
        totals: Totals {
            // Codex reports input inclusive of the cached portion.
            uncached_input: u.input - u.cached - u.cache_write,
            cached_input: u.cached,
            cache_creation: u.cache_write,
            output: u.output,
            reasoning: u.reasoning,
        },
        cache_creation_1h: 0,
        reported_cost_usd: None,
        speed: st.speed,
        dedupe_key,
    }
}

/// One rollout line against the file's running state.
pub fn parse_codex_line(line: &str, st: &mut CodexState) -> Vec<UsageRecord> {
    let Ok(Value::Object(record)) = serde_json::from_str::<Value>(line) else { return vec![] };
    let Some(payload) = record.get("payload").and_then(Value::as_object) else { return vec![] };
    let kind = s(&record, "type");
    let ptype = s(payload, "type");

    if kind == Some("session_meta") {
        // Only the first meta identifies this session; copied ancestor metas would misattribute.
        if st.saw_session_meta {
            return vec![];
        }
        st.saw_session_meta = true;
        if let Some(id) = s(payload, "id").or_else(|| s(payload, "session_id")) {
            st.session_id = id.to_string();
        }
        if let Some(ts) = parse_timestamp_ms(record.get("timestamp"))
            && is_forked_session_meta(payload)
        {
            st.suppressing_fork_copies = true;
            st.fork_copy_anchor_ms = ts;
        }
        return vec![];
    }
    if kind == Some("turn_context") {
        st.ledger_active = false;
        if let Some(m) = s(payload, "model") {
            st.model = m.to_string();
        }
        return vec![];
    }
    // Request ledgers include spending that context snapshots can omit.
    if kind == Some("token_usage_record") {
        let (Some(ts), Some(u)) = (parse_timestamp_ms(record.get("timestamp")), read_codex_usage(payload.get("usage"))) else { return vec![] };
        if st.model.is_empty() || is_fork_copy(st, ts) {
            return vec![];
        }
        let Some(response_id) = s(payload, "response_id").filter(|r| !r.is_empty()) else {
            st.ledger_active = false;
            return vec![];
        };
        st.ledger_active = true;
        st.last_cumulative = advance(st.last_cumulative, &u);
        let key = serde_json::json!(["codex", st.session_id, response_id]).to_string();
        return vec![codex_record(st, &u, ts, Some(key))];
    }
    if ptype == Some("thread_settings_applied") {
        if let Some(settings) = payload.get("thread_settings").and_then(Value::as_object) {
            st.speed = codex_speed(s(settings, "service_tier"));
        }
        return vec![];
    }
    if ptype != Some("token_count") {
        return vec![];
    }
    let Some(info) = payload.get("info").and_then(Value::as_object) else { return vec![] };
    let Some(ts) = parse_timestamp_ms(record.get("timestamp")) else { return vec![] };
    if st.model.is_empty() {
        return vec![];
    }
    let last = read_codex_usage(info.get("last_token_usage"));
    let has_cumulative = info.get("total_token_usage").is_some_and(|v| !v.is_null());
    let cumulative = if has_cumulative { read_codex_usage(info.get("total_token_usage")) } else { None };

    if is_fork_copy(st, ts) {
        // Copied history is billed in the parent, but sets the child's baseline.
        if let Some(c) = cumulative {
            st.last_cumulative = Some(c);
        } else if !has_cumulative && let Some(l) = last
            && Some(l) != st.last_signature
        {
            st.last_cumulative = advance(st.last_cumulative, &l);
        }
        st.last_signature = last;
        return vec![];
    }
    // Identified requests are authoritative; snapshots only rebase.
    if st.ledger_active {
        if let Some(c) = cumulative {
            st.last_cumulative = Some(c);
        }
        return vec![];
    }
    let previous = st.last_cumulative;
    if let Some(c) = cumulative {
        st.last_cumulative = Some(c);
    }
    let Some(last) = last.filter(|_| !(has_cumulative && cumulative.is_none())) else {
        st.malformed.push(ts);
        return vec![];
    };
    // Zero-component counters report context size, not a request.
    if last.input + last.output == 0 {
        st.last_signature = None;
        return vec![];
    }
    if let (Some(c), Some(p)) = (cumulative, previous)
        && c == p
    {
        return vec![]; // re-emitted counters
    }
    if last.total != last.input + last.output {
        st.malformed.push(ts);
        return vec![];
    }
    if cumulative.is_none() {
        if st.last_signature == Some(last) {
            return vec![];
        }
        match advance(previous, &last) {
            Some(a) => st.last_cumulative = Some(a),
            None => {
                st.malformed.push(ts);
                return vec![];
            }
        }
    }
    st.last_signature = Some(last);
    vec![codex_record(st, &last, ts, None)]
}

/* ------------------------------------------------------------------ */
/* Files                                                               */
/* ------------------------------------------------------------------ */

/// Keeps the first copy of a key, merging later copies into it (max per token channel).
pub fn merge_copies(held: &UsageRecord, copy: &UsageRecord) -> UsageRecord {
    let reported = match (held.reported_cost_usd, copy.reported_cost_usd) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    UsageRecord {
        totals: held.totals.max(&copy.totals),
        cache_creation_1h: held.cache_creation_1h.max(copy.cache_creation_1h),
        reported_cost_usd: reported,
        ..held.clone()
    }
}

pub fn dedupe_within_file(records: Vec<UsageRecord>) -> Vec<UsageRecord> {
    let mut kept: Vec<UsageRecord> = Vec::with_capacity(records.len());
    let mut first: HashMap<String, usize> = HashMap::new();
    for r in records {
        if let Some(k) = &r.dedupe_key {
            if let Some(&i) = first.get(k) {
                kept[i] = merge_copies(&kept[i], &r);
                continue;
            }
            first.insert(k.clone(), kept.len());
        }
        kept.push(r);
    }
    kept
}

const CLAUDE_MARKERS: &[&str] = &["\"usage\""];
const CODEX_MARKERS: &[&str] = &["\"token_count\"", "\"token_usage_record\"", "\"turn_context\"", "\"thread_settings_applied\"", "\"session_meta\""];

/// Parses a whole transcript (lines that cannot carry usage are skipped before JSON parsing).
pub fn parse_transcript(provider: Provider, text: &str) -> (Vec<UsageRecord>, Vec<i64>) {
    let markers = if provider == Provider::Claude { CLAUDE_MARKERS } else { CODEX_MARKERS };
    let mut st = CodexState::default();
    let mut out = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() || !markers.iter().any(|m| line.contains(m)) {
            continue;
        }
        match provider {
            Provider::Claude => out.extend(parse_claude_line(line)),
            Provider::Codex => out.extend(parse_codex_line(line, &mut st)),
        }
    }
    (dedupe_within_file(out), st.malformed)
}

/// All `.jsonl` files below `root` modified at or after `since_ms`, in directory order.
pub fn list_transcripts(root: &Path, since_ms: i64) -> Vec<(PathBuf, u64, i64)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries.into_iter().rev() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() && p.extension().is_some_and(|x| x == "jsonl")
                && let Ok(md) = e.metadata()
            {
                let mtime = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
                if mtime >= since_ms {
                    out.push((p, md.len(), mtime));
                }
            }
        }
    }
    out
}

/* ------------------------------------------------------------------ */
/* Pricing (LiteLLM's model_prices_and_context_window.json)            */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TokenRates {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_creation: f64,
    pub cache_creation_1h: f64,
}

impl TokenRates {
    fn scale(&self, m: f64) -> TokenRates {
        TokenRates { input: self.input * m, output: self.output * m, cache_read: self.cache_read * m, cache_creation: self.cache_creation * m, cache_creation_1h: self.cache_creation_1h * m }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpeedRates {
    pub standard: TokenRates,
    pub fast: Option<TokenRates>,
    pub ultrafast: Option<TokenRates>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelRate {
    pub base: SpeedRates,
    /// (threshold tokens, rates), by descending threshold.
    pub context_tiers: Vec<(u64, SpeedRates)>,
}

pub type RateTable = HashMap<String, ModelRate>;

fn num(e: &Map<String, Value>, k: &str) -> Option<f64> {
    e.get(k).and_then(Value::as_f64).filter(|v| v.is_finite())
}

// Missing cache rates fall back to input pricing, a missing 1-hour write rate to the 5-minute one.
fn read_token_rates(e: &Map<String, Value>, suffix: &str, standard: Option<&TokenRates>, output_fallback: Option<f64>) -> Option<TokenRates> {
    let input = num(e, &format!("input_cost_per_token{suffix}"))?;
    let output = num(e, &format!("output_cost_per_token{suffix}")).or(output_fallback)?;
    let scaled = |field: fn(&TokenRates) -> f64, fallback: f64| match standard {
        Some(st) if st.input > 0. => field(st) / st.input * input,
        _ => fallback,
    };
    let cache_creation = num(e, &format!("cache_creation_input_token_cost{suffix}")).unwrap_or_else(|| scaled(|r| r.cache_creation, input));
    Some(TokenRates {
        input,
        output,
        cache_read: num(e, &format!("cache_read_input_token_cost{suffix}")).unwrap_or_else(|| scaled(|r| r.cache_read, input)),
        cache_creation,
        cache_creation_1h: num(e, &format!("cache_creation_input_token_cost_above_1hr{suffix}")).unwrap_or_else(|| scaled(|r| r.cache_creation_1h, cache_creation)),
    })
}

fn read_speed_rates(e: &Map<String, Value>, standard: TokenRates, suffix: &str) -> SpeedRates {
    let multiple = e.get("provider_specific_entry").and_then(|v| v.get("fast")).and_then(Value::as_f64).filter(|m| m.is_finite() && *m > 0.);
    SpeedRates {
        standard,
        fast: match multiple {
            Some(m) => Some(standard.scale(m)),
            None => read_token_rates(e, &format!("{suffix}_priority"), Some(&standard), None),
        },
        ultrafast: read_token_rates(e, &format!("{suffix}_ultrafast"), Some(&standard), None),
    }
}

fn read_context_tiers(e: &Map<String, Value>, base: &TokenRates) -> Vec<(u64, SpeedRates)> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"^input_cost_per_token_above_(\d{1,7})k_tokens(?:_priority|_ultrafast)?$").unwrap());
    let mut thresholds: Vec<u64> = e.keys().filter_map(|k| re.captures(k).and_then(|c| c[1].parse().ok())).collect();
    thresholds.sort_unstable();
    thresholds.dedup();
    let mut tiers: Vec<(u64, SpeedRates)> = thresholds
        .into_iter()
        .map(|t| {
            let suffix = format!("_above_{t}k_tokens");
            let standard = read_token_rates(e, &suffix, Some(base), Some(base.output)).unwrap_or(*base);
            (t * 1000, read_speed_rates(e, standard, &suffix))
        })
        .collect();
    tiers.sort_by(|a, b| b.0.cmp(&a.0));
    tiers
}

const FIRST_PARTY: &[&str] = &["anthropic", "deepseek", "gemini", "meta", "mistral", "openai", "xai"];

/// Drops models missing input or output rates; adds bare aliases for provider-prefixed names.
pub fn parse_rate_table(doc: &Value) -> RateTable {
    let mut table = RateTable::new();
    let Some(obj) = doc.as_object() else { return table };
    for (name, raw) in obj {
        let Some(e) = raw.as_object() else { continue };
        let Some(standard) = read_token_rates(e, "", None, None) else { continue };
        let key = name.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        table.insert(key, ModelRate { base: read_speed_rates(e, standard, ""), context_tiers: read_context_tiers(e, &standard) });
    }
    let mut aliases: HashMap<String, (Option<ModelRate>, bool)> = HashMap::new();
    let mut keys: Vec<&String> = table.keys().collect();
    keys.sort();
    for key in keys {
        let rate = &table[key];
        let alias = match key.rfind('/') {
            None => key.strip_prefix("anthropic.").unwrap_or(key).to_string(),
            Some(i) => key[i + 1..].to_string(),
        };
        if alias.is_empty() || &alias == key || table.contains_key(&alias) {
            continue;
        }
        let first_party = key.find('/').is_some_and(|i| FIRST_PARTY.contains(&&key[..i]));
        match aliases.get(&alias) {
            None => {
                aliases.insert(alias, (Some(rate.clone()), first_party));
            }
            Some((_, held_fp)) if first_party && !held_fp => {
                aliases.insert(alias, (Some(rate.clone()), first_party));
            }
            Some((Some(held), held_fp)) if *held_fp == first_party && held.base.standard != rate.base.standard => {
                aliases.insert(alias, (None, first_party)); // conflicting resellers: leave unpriced
            }
            _ => {}
        }
    }
    for (alias, (rate, _)) in aliases {
        if let Some(r) = rate {
            table.insert(alias, r);
        }
    }
    table
}

/// The bundled LiteLLM snapshot (usage_rates.json, regenerated by scripts/make-usage-rates.mjs).
pub fn snapshot_rates() -> &'static RateTable {
    static T: OnceLock<RateTable> = OnceLock::new();
    T.get_or_init(|| {
        let doc: Value = serde_json::from_str(include_str!("usage_rates.json")).unwrap_or(Value::Null);
        parse_rate_table(doc.get("document").unwrap_or(&Value::Null))
    })
}

/// Synthetic messages are unbilled; bare family names are generation-ambiguous.
const UNPRICEABLE: &[&str] = &["<synthetic>", "synthetic", "opus", "sonnet", "haiku", "fable"];

pub fn lookup_rate<'a>(table: &'a RateTable, model: &str) -> Option<&'a ModelRate> {
    let key = model.trim().to_lowercase();
    // Claude's bracketed context variants price at the base tier.
    let key = key.split('[').next().unwrap_or("").to_string();
    let bare = key.rsplit('/').next().unwrap_or("");
    if bare.is_empty() || UNPRICEABLE.contains(&bare) {
        return None;
    }
    table.get(&key)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostSource {
    ModelPriced,
    ProviderReported,
    Unpriced,
}

/// Cost split by token type: input, cache read, cache write, output.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CategoryCost {
    pub input: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub output: f64,
}

impl CategoryCost {
    fn sum(&self) -> f64 {
        self.input + self.cache_read + self.cache_write + self.output
    }
    fn add(&mut self, o: &CategoryCost) {
        self.input += o.input;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
        self.output += o.output;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Priced {
    pub cost_usd: f64,
    pub source: CostSource,
    pub category: Option<CategoryCost>,
    pub speed_premium_usd: f64,
    pub cache_savings_usd: f64,
}

fn rates_at(rate: &ModelRate, speed: Speed, totals: &Totals) -> TokenRates {
    let prompt = totals.prompt();
    let tier = rate.context_tiers.iter().find(|(t, _)| prompt > *t).map(|(_, r)| r);
    let pick = |r: &SpeedRates| match speed {
        Speed::Standard => Some(r.standard),
        Speed::Fast => r.fast,
        Speed::Ultrafast => r.ultrafast,
    };
    match speed {
        Speed::Standard => tier.unwrap_or(&rate.base).standard,
        _ => tier.and_then(pick).or_else(|| pick(&rate.base)).unwrap_or(tier.unwrap_or(&rate.base).standard),
    }
}

fn cost_by_category(r: &UsageRecord, rates: &TokenRates) -> CategoryCost {
    let t = &r.totals;
    let one_hour = r.cache_creation_1h.min(t.cache_creation);
    CategoryCost {
        input: t.uncached_input as f64 * rates.input,
        cache_read: t.cached_input as f64 * rates.cache_read,
        cache_write: (t.cache_creation - one_hour) as f64 * rates.cache_creation + one_hour as f64 * rates.cache_creation_1h,
        output: t.output as f64 * rates.output,
    }
}

/// Prices one record. Reasoning tokens are part of output and never charged twice.
pub fn price(table: &RateTable, r: &UsageRecord) -> Priced {
    let reported = r.reported_cost_usd.filter(|c| c.is_finite());
    let unsplit = |cost, source, savings| Priced { cost_usd: cost, source, category: None, speed_premium_usd: 0., cache_savings_usd: savings };
    let Some(rate) = lookup_rate(table, &r.model) else {
        return match reported {
            Some(c) => unsplit(c, CostSource::ProviderReported, 0.),
            None => unsplit(0., CostSource::Unpriced, 0.),
        };
    };
    let eff = rates_at(rate, r.speed, &r.totals);
    let savings = r.totals.cached_input as f64 * (eff.input - eff.cache_read);
    let list = cost_by_category(r, &eff);
    let list_usd = list.sum();
    if let Some(c) = reported
        && list_usd <= 0.
    {
        return unsplit(c, CostSource::ProviderReported, savings);
    }
    let premium = if r.speed == Speed::Standard { 0. } else { list_usd - cost_by_category(r, &rates_at(rate, Speed::Standard, &r.totals)).sum() };
    let scale = reported.map(|c| c / list_usd).unwrap_or(1.);
    Priced {
        cost_usd: reported.unwrap_or(list_usd),
        source: if reported.is_some() { CostSource::ProviderReported } else { CostSource::ModelPriced },
        category: Some(CategoryCost { input: list.input * scale, cache_read: list.cache_read * scale, cache_write: list.cache_write * scale, output: list.output * scale }),
        speed_premium_usd: premium * scale,
        cache_savings_usd: savings,
    }
}

/* ------------------------------------------------------------------ */
/* Window                                                              */
/* ------------------------------------------------------------------ */

const HOUR_MS: i64 = 3_600_000;
/// mtime slack includes writes just before local midnight on the window's first day.
const MTIME_SLACK_MS: i64 = 36 * HOUR_MS;

/// The page's time ranges (Electron WINDOW_OPTIONS).
pub const WINDOW_DAYS: [u32; 4] = [1, 7, 30, 90];

pub fn window_label(days: u32) -> &'static str {
    match days {
        1 => tr!("24 Std.", "24 h"),
        7 => tr!("7 Tage", "7 days"),
        30 => tr!("30 Tage", "30 days"),
        _ => tr!("90 Tage", "90 days"),
    }
}

/// A reporting window: whole local days, or the last 24 hours by the hour (`days == 1`).
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub days: u32,
    pub since_day: NaiveDate,
    pub until_day: NaiveDate,
    /// [since, until) for the hourly view.
    pub hourly: Option<(i64, i64)>,
}

fn local_day(ms: i64) -> Option<NaiveDate> {
    Local.timestamp_millis_opt(ms).single().map(|d| d.date_naive())
}

/// Electron's makeWindow: `days` calendar days ending today, or the last 24 h when `days == 1`.
pub fn make_window(days: u32, now_ms: i64) -> Window {
    let until_day = local_day(now_ms).unwrap_or_default();
    if days <= 1 {
        let until = now_ms / 60_000 * 60_000;
        let since = until - 24 * HOUR_MS;
        return Window { days: 1, since_day: local_day(since).unwrap_or(until_day), until_day, hourly: Some((since, until)) };
    }
    let since_day = until_day - chrono::Days::new(days as u64 - 1);
    Window { days, since_day, until_day, hourly: None }
}

impl Window {
    pub fn start_ms(&self) -> i64 {
        match self.hourly {
            Some((s, _)) => s,
            None => Local.from_local_datetime(&self.since_day.and_hms_opt(0, 0, 0).unwrap()).earliest().map(|d| d.timestamp_millis()).unwrap_or(0),
        }
    }
    /// Number of periods (days or hours) on the chart.
    pub fn periods(&self) -> usize {
        match self.hourly {
            Some((s, u)) => ((u - s + HOUR_MS - 1) / HOUR_MS) as usize,
            None => ((self.until_day - self.since_day).num_days() + 1) as usize,
        }
    }
    /// Which period a timestamp falls into, if any.
    pub fn period_of(&self, ms: i64) -> Option<usize> {
        match self.hourly {
            Some((s, u)) => (ms >= s && ms < u).then(|| ((ms - s) / HOUR_MS) as usize),
            None => {
                let d = local_day(ms)?;
                (d >= self.since_day && d <= self.until_day).then(|| (d - self.since_day).num_days() as usize)
            }
        }
    }
    /// "8. Dez." per day, "14:00" per hour.
    pub fn period_label(&self, i: usize) -> String {
        match self.hourly {
            Some((s, _)) => {
                let t = Local.timestamp_millis_opt(s + i as i64 * HOUR_MS).single();
                t.map(|t| format!("{:02}:{:02}", t.hour(), t.minute())).unwrap_or_default()
            }
            None => day_short(self.since_day + chrono::Days::new(i as u64)),
        }
    }
    /// "9. Nov. bis 8. Dez." / "7.12. 14:05 bis 8.12. 14:05".
    pub fn label(&self) -> String {
        match self.hourly {
            Some((s, u)) => {
                let f = |ms: i64| Local.timestamp_millis_opt(ms).single().map(|t| trf!("{}.{}. {:02}:{:02}", "{}/{} {:02}:{:02}", t.day(), t.month(), t.hour(), t.minute())).unwrap_or_default();
                trf!("{} bis {}", "{} to {}", f(s), f(u))
            }
            None => trf!("{} bis {}", "{} to {}", day_short(self.since_day), day_short(self.until_day)),
        }
    }
}

/// de-DE `{ month: "short", day: "numeric" }`: "8. Dez.".
pub fn day_short(d: NaiveDate) -> String {
    crate::time::format_day_month(d)
}

/* ------------------------------------------------------------------ */
/* Aggregation                                                         */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Default)]
struct Bucket {
    totals: Totals,
    cost: f64,
    savings: f64,
    category: CategoryCost,
    /// Cost of records priced without a split (provider-reported only).
    unsplit: f64,
    fast_cost: f64,
    ultrafast_cost: f64,
    premium: f64,
    records: u64,
    unpriced_records: u64,
    unpriced_tokens: u64,
    sessions: HashSet<String>,
}

impl Bucket {
    fn accumulate(&mut self, r: &UsageRecord, rates: &RateTable) {
        let p = price(rates, r);
        self.totals.add(&r.totals);
        self.cost += p.cost_usd;
        match p.category {
            Some(c) => self.category.add(&c),
            None => self.unsplit += p.cost_usd,
        }
        match r.speed {
            Speed::Fast => self.fast_cost += p.cost_usd,
            Speed::Ultrafast => self.ultrafast_cost += p.cost_usd,
            Speed::Standard => {}
        }
        self.premium += p.speed_premium_usd;
        self.savings += p.cache_savings_usd;
        self.records += 1;
        if p.source == CostSource::Unpriced {
            self.unpriced_records += 1;
            self.unpriced_tokens += r.totals.total();
        }
    }
}

type BucketKey = (usize, Provider, String);

/// Deduplicates across the whole scan (Claude copies records into resumed/forked transcripts).
pub struct Aggregator<'a> {
    window: &'a Window,
    rates: &'a RateTable,
    buckets: HashMap<BucketKey, Bucket>,
    /// key -> (merged record, bucket it counts in; None = first copy outside the window)
    seen: HashMap<String, (UsageRecord, Option<BucketKey>)>,
    order: Vec<String>,
}

impl<'a> Aggregator<'a> {
    pub fn new(window: &'a Window, rates: &'a RateTable) -> Self {
        Aggregator { window, rates, buckets: HashMap::new(), seen: HashMap::new(), order: Vec::new() }
    }

    /// Adds one record; true if it counts in the window.
    pub fn add(&mut self, r: UsageRecord) -> bool {
        if let Some(k) = &r.dedupe_key
            && let Some((held, bucket)) = self.seen.get_mut(k)
        {
            if bucket.is_some() {
                *held = merge_copies(held, &r);
            }
            return false;
        }
        let key = self.window.period_of(r.timestamp_ms).map(|p| (p, r.provider, r.model.clone()));
        if let Some(k) = &key {
            let b = self.buckets.entry(k.clone()).or_default();
            if !r.session_id.is_empty() {
                b.sessions.insert(r.session_id.clone());
            }
            // keyed usage is counted in finish(), once all its copies are merged
            if r.dedupe_key.is_none() {
                b.accumulate(&r, self.rates);
            }
        }
        let counted = key.is_some();
        if let Some(dk) = r.dedupe_key.clone() {
            self.order.push(dk.clone());
            self.seen.insert(dk, (r, key));
        }
        counted
    }

    pub fn finish(mut self) -> UsageReport {
        for k in std::mem::take(&mut self.order) {
            if let Some((r, Some(bk))) = self.seen.remove(&k)
                && let Some(b) = self.buckets.get_mut(&bk)
            {
                b.accumulate(&r, self.rates);
            }
        }
        UsageReport::from_buckets(self.window.clone(), self.buckets)
    }
}

/* ------------------------------------------------------------------ */
/* Report (Electron's usageMerge, one local environment)               */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Figure {
    pub cost_usd: f64,
    pub tokens: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PeriodTotals {
    pub cost_usd: f64,
    pub tokens: u64,
    /// Indexed by [`Provider::index`].
    pub by_provider: [Figure; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderTotals {
    pub provider: Provider,
    pub cost_usd: f64,
    pub tokens: u64,
    pub sessions: usize,
    pub cost_share: f64,
    pub token_share: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelTotals {
    pub provider: Provider,
    pub model: String,
    pub cost_usd: f64,
    pub tokens: u64,
    pub totals: Totals,
    pub records: u64,
    pub unpriced_records: u64,
    pub unpriced_tokens: u64,
    pub cost_share: f64,
    pub token_share: f64,
}

impl ModelTotals {
    /// No record of this model had a price.
    pub fn cost_unknown(&self) -> bool {
        self.records > 0 && self.unpriced_records == self.records
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsageReport {
    pub window: Window,
    pub periods: Vec<PeriodTotals>,
    pub providers: Vec<ProviderTotals>,
    /// By cost, then tokens, descending.
    pub models: Vec<ModelTotals>,
    pub totals: Totals,
    pub cost_usd: f64,
    pub cache_savings_usd: f64,
    pub category: CategoryCost,
    pub unsplit_cost_usd: f64,
    pub fast_cost_usd: f64,
    pub ultrafast_cost_usd: f64,
    pub speed_premium_usd: f64,
    pub sessions: usize,
    pub records: u64,
    pub unpriced_records: u64,
    /// Malformed records skipped while reading, in the window.
    pub malformed: usize,
}

impl UsageReport {
    pub fn total_tokens(&self) -> u64 {
        self.totals.total()
    }
    pub fn unpriced_share(&self) -> f64 {
        if self.records == 0 { 0. } else { self.unpriced_records as f64 / self.records as f64 }
    }
    pub fn empty(window: Window) -> UsageReport {
        UsageReport::from_buckets(window, HashMap::new())
    }

    fn from_buckets(window: Window, buckets: HashMap<BucketKey, Bucket>) -> UsageReport {
        let mut periods = vec![PeriodTotals::default(); window.periods()];
        let mut models: HashMap<(Provider, String), ModelTotals> = HashMap::new();
        let mut prov_sessions: [HashSet<String>; 2] = Default::default();
        let mut prov: [Figure; 2] = Default::default();
        let mut all_sessions: HashSet<String> = HashSet::new();
        let mut r = UsageReport {
            window,
            periods: vec![],
            providers: vec![],
            models: vec![],
            totals: Totals::default(),
            cost_usd: 0.,
            cache_savings_usd: 0.,
            category: CategoryCost::default(),
            unsplit_cost_usd: 0.,
            fast_cost_usd: 0.,
            ultrafast_cost_usd: 0.,
            speed_premium_usd: 0.,
            sessions: 0,
            records: 0,
            unpriced_records: 0,
            malformed: 0,
        };
        for ((period, provider, model), b) in buckets {
            let tokens = b.totals.total();
            if let Some(p) = periods.get_mut(period) {
                p.cost_usd += b.cost;
                p.tokens += tokens;
                let f = &mut p.by_provider[provider.index()];
                f.cost_usd += b.cost;
                f.tokens += tokens;
            }
            let f = &mut prov[provider.index()];
            f.cost_usd += b.cost;
            f.tokens += tokens;
            prov_sessions[provider.index()].extend(b.sessions.iter().cloned());
            all_sessions.extend(b.sessions.into_iter());
            let m = models.entry((provider, model.clone())).or_insert_with(|| ModelTotals {
                provider,
                model,
                cost_usd: 0.,
                tokens: 0,
                totals: Totals::default(),
                records: 0,
                unpriced_records: 0,
                unpriced_tokens: 0,
                cost_share: 0.,
                token_share: 0.,
            });
            m.cost_usd += b.cost;
            m.tokens += tokens;
            m.totals.add(&b.totals);
            m.records += b.records;
            m.unpriced_records += b.unpriced_records;
            m.unpriced_tokens += b.unpriced_tokens;
            r.totals.add(&b.totals);
            r.cost_usd += b.cost;
            r.cache_savings_usd += b.savings;
            r.category.add(&b.category);
            r.unsplit_cost_usd += b.unsplit;
            r.fast_cost_usd += b.fast_cost;
            r.ultrafast_cost_usd += b.ultrafast_cost;
            r.speed_premium_usd += b.premium;
            r.records += b.records;
            r.unpriced_records += b.unpriced_records;
        }
        let share = |part: f64, whole: f64| if whole > 0. { part / whole } else { 0. };
        let total_tokens = r.totals.total() as f64;
        r.providers = Provider::ALL
            .iter()
            .map(|&p| {
                let f = prov[p.index()];
                ProviderTotals {
                    provider: p,
                    cost_usd: f.cost_usd,
                    tokens: f.tokens,
                    sessions: prov_sessions[p.index()].len(),
                    cost_share: share(f.cost_usd, r.cost_usd),
                    token_share: share(f.tokens as f64, total_tokens),
                }
            })
            .collect();
        let mut models: Vec<ModelTotals> = models.into_values().collect();
        for m in &mut models {
            m.cost_share = share(m.cost_usd, r.cost_usd);
            m.token_share = share(m.tokens as f64, total_tokens);
        }
        models.sort_by(|a, b| b.cost_usd.total_cmp(&a.cost_usd).then(b.tokens.cmp(&a.tokens)).then(a.model.cmp(&b.model)));
        r.models = models;
        r.periods = periods;
        r.sessions = all_sessions.len();
        r
    }

    /// Providers with any usage, ranked by the metric (Electron rankProvidersByMetric).
    pub fn active_providers(&self, by_cost: bool) -> Vec<&ProviderTotals> {
        let mut v: Vec<&ProviderTotals> = self.providers.iter().filter(|p| p.tokens > 0 || p.cost_usd > 0.).collect();
        v.sort_by(|a, b| if by_cost { b.cost_usd.total_cmp(&a.cost_usd) } else { b.tokens.cmp(&a.tokens) });
        v
    }
}

/* ------------------------------------------------------------------ */
/* Scanner (UsageSummaryService)                                       */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
pub struct Source {
    pub provider: Provider,
    /// ~/.claude/projects or $CODEX_HOME/sessions
    pub dir: PathBuf,
}

/// The transcript folders of the enabled providers (Electron main.ts usageSummaryService sources).
pub fn default_sources(claude_enabled: bool, codex_enabled: bool, codex_home_setting: &str) -> Vec<Source> {
    let mut v = Vec::new();
    if claude_enabled {
        v.push(Source { provider: Provider::Claude, dir: crate::provider_status::claude_config_dir().join("projects") });
    }
    if codex_enabled {
        v.push(Source { provider: Provider::Codex, dir: crate::provider_status::codex_home(codex_home_setting).join("sessions") });
    }
    v
}

struct CachedFile {
    provider: Provider,
    size: u64,
    mtime: i64,
    records: Vec<UsageRecord>,
    malformed: Vec<i64>,
}

/// Keeps parsed files between scans; a file is reread only when its size or mtime changed.
#[derive(Default)]
pub struct Scanner {
    files: HashMap<PathBuf, CachedFile>,
}

impl Scanner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scan(&mut self, sources: &[Source], window: &Window, rates: &RateTable) -> UsageReport {
        let since = window.start_ms() - MTIME_SLACK_MS;
        let mut order: Vec<(usize, PathBuf)> = Vec::new();
        let mut todo: Vec<(Provider, PathBuf, u64, i64)> = Vec::new();
        for (si, src) in sources.iter().enumerate() {
            for (p, size, mtime) in list_transcripts(&src.dir, since) {
                let fresh = self.files.get(&p).is_some_and(|c| c.provider == src.provider && c.size == size && c.mtime == mtime);
                if !fresh {
                    todo.push((src.provider, p.clone(), size, mtime));
                }
                order.push((si, p));
            }
        }
        // parse changed files on a few threads
        let parsed: Vec<(PathBuf, CachedFile)> = std::thread::scope(|scope| {
            let chunks: Vec<&[(Provider, PathBuf, u64, i64)]> = todo.chunks(todo.len().div_ceil(4).max(1)).collect();
            let handles: Vec<_> = chunks
                .into_iter()
                .map(|chunk| {
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .filter_map(|(provider, p, size, mtime)| {
                                let bytes = std::fs::read(p).ok()?;
                                let text = String::from_utf8_lossy(&bytes);
                                let (records, malformed) = parse_transcript(*provider, &text);
                                Some((p.clone(), CachedFile { provider: *provider, size: *size, mtime: *mtime, records, malformed }))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        });
        self.files.extend(parsed);
        let files: Vec<&CachedFile> = order.iter().filter_map(|(_, p)| self.files.get(p)).collect();
        let report = aggregate_files(&files.iter().map(|f| (f.records.as_slice(), f.malformed.as_slice())).collect::<Vec<_>>(), window, rates);
        // forget deleted files; older ones stay cached for a wider window later
        let listed: HashSet<&PathBuf> = order.iter().map(|(_, p)| p).collect();
        let gone: Vec<PathBuf> = self.files.keys().filter(|p| !listed.contains(p) && !p.exists()).cloned().collect();
        for p in gone {
            self.files.remove(&p);
        }
        report
    }
}

/// Aggregates the records of several files. Sessions whose records appear in more than one file
/// (moved Codex rollouts) are deduplicated by content.
pub fn aggregate_files(files: &[(&[UsageRecord], &[i64])], window: &Window, rates: &RateTable) -> UsageReport {
    let mut first_file: HashMap<&str, usize> = HashMap::new();
    let mut cross: HashSet<&str> = HashSet::new();
    for (fi, (records, _)) in files.iter().enumerate() {
        for r in records.iter().filter(|r| r.provider == Provider::Codex && !r.session_id.is_empty()) {
            match first_file.get(r.session_id.as_str()) {
                None => {
                    first_file.insert(&r.session_id, fi);
                }
                Some(&f) if f != fi => {
                    cross.insert(&r.session_id);
                }
                _ => {}
            }
        }
    }
    let mut agg = Aggregator::new(window, rates);
    let mut malformed = 0;
    for (records, bad) in files {
        malformed += bad.iter().filter(|t| window.period_of(**t).is_some()).count();
        let mut occurrences: HashMap<String, usize> = HashMap::new();
        for r in records.iter() {
            let mut r = r.clone();
            if r.provider == Provider::Codex && cross.contains(r.session_id.as_str()) {
                let t = &r.totals;
                let k = format!("{}|{}|{}|{}|{}/{}/{}/{}/{}", r.provider.id(), r.session_id, r.timestamp_ms, r.model, t.uncached_input, t.cached_input, t.cache_creation, t.output, t.reasoning);
                let n = occurrences.entry(k.clone()).or_default();
                *n += 1;
                r.dedupe_key = Some(format!("{k}:{n}"));
            }
            agg.add(r);
        }
    }
    let mut report = agg.finish();
    report.malformed = malformed;
    report
}

/* ------------------------------------------------------------------ */
/* Formatting (shared/usage/usageFormat.ts, de-DE)                     */
/* ------------------------------------------------------------------ */

fn group_thousands(int: &str) -> String {
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// "1.234,56 $".
pub fn format_usd(v: f64) -> String {
    let neg = v < 0.;
    let cents = (v.abs() * 100.).round() as u64;
    let s = format!("{}{},{:02} $", if neg { "-" } else { "" }, group_thousands(&(cents / 100).to_string()), cents % 100);
    s
}

/// Fixed conversion rate for showing the providers' dollar prices in euros (approximate, labelled as such).
pub const USD_EUR: f64 = 0.86;

/// A dollar amount shown in euros, German format: "≈ 1.061,73 €".
pub fn format_eur(usd: f64) -> String {
    let v = usd * USD_EUR;
    let neg = v < 0.;
    let cents = (v.abs() * 100.).round() as u64;
    let (sign, whole, cents) = (if neg { "-" } else { "" }, group_thousands(&(cents / 100).to_string()), cents % 100);
    trf!("≈ {sign}{whole},{cents:02} €", "≈ {sign}€{whole}.{cents:02}")
}

/// "1.234".
pub fn format_count(v: u64) -> String {
    group_thousands(&v.to_string())
}

fn trim_scaled(v: f64) -> String {
    let digits = if v.abs() >= 100. { 0 } else if v.abs() >= 10. { 1 } else { 2 };
    let s = format!("{v:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    crate::i18n::decimal(s)
}

/// "999", "1,5K", "12,3M", "1B".
pub fn format_tokens(v: u64) -> String {
    if v < 1000 {
        return v.to_string();
    }
    const SUFFIX: [&str; 4] = ["K", "M", "B", "T"];
    let mut scaled = v as f64 / 1e3;
    let mut unit = 0;
    // choose the unit after rounding, so 999,999 reads 1M rather than 1000K
    while trim_scaled(scaled).replace(',', ".").parse::<f64>().unwrap_or(0.) >= 1e3 && unit < SUFFIX.len() - 1 {
        scaled /= 1e3;
        unit += 1;
    }
    format!("{}{}", trim_scaled(scaled), SUFFIX[unit])
}

/// "12,5 %", "<0,1 %", ">99,9 %".
pub fn format_percent(share: f64) -> String {
    let p = share * 100.;
    if p > 0. && p < 0.1 {
        return tr!("<0,1 %", "<0.1%").into();
    }
    if p < 100. && p > 99.9 {
        return tr!(">99,9 %", ">99.9%").into();
    }
    let p = crate::i18n::decimal(format!("{p:.1}"));
    trf!("{p} %", "{p}%")
}

pub fn sessions_label(n: usize) -> String {
    if n == 1 { tr!("1 Sitzung", "1 session").into() } else { trf!("{} Sitzungen", "{} sessions", format_count(n as u64)) }
}

/// A "nice" axis for a chart peak: (max, ticks) with about four steps.
pub fn nice_scale(peak: f64, ticks: usize) -> (f64, Vec<f64>) {
    if peak <= 0. || !peak.is_finite() {
        return (0., vec![0.]);
    }
    let raw = peak / ticks.max(1) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1., 2., 2.5, 5., 10.].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10. * mag);
    let max = (peak / step).ceil() * step;
    let mut out = Vec::new();
    let mut v = 0.;
    while v <= max + step * 1e-6 {
        out.push(v);
        v += step;
    }
    (max, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude_line(id: &str, ts: &str, model: &str, input: u64, output: u64, cached: u64) -> String {
        serde_json::json!({
            "type": "assistant", "timestamp": ts, "sessionId": "s1", "requestId": "r-".to_string() + id,
            "message": {"id": id, "model": model, "usage": {"input_tokens": input, "output_tokens": output, "cache_read_input_tokens": cached, "cache_creation_input_tokens": 0}}
        })
        .to_string()
    }

    fn day_window(day: &str, days: u32) -> Window {
        let until = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
        Window { days, since_day: until - chrono::Days::new(days as u64 - 1), until_day: until, hourly: None }
    }

    fn local_ts(day: &str, hour: u32) -> String {
        let d = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap().and_hms_opt(hour, 0, 0).unwrap();
        Local.from_local_datetime(&d).unwrap().to_rfc3339()
    }

    #[test]
    fn parses_claude_assistant_usage() {
        let r = parse_claude_line(&claude_line("m1", "2026-12-08T10:00:00Z", "claude-sonnet-4-5", 100, 50, 1000));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].totals, Totals { uncached_input: 100, cached_input: 1000, cache_creation: 0, output: 50, reasoning: 0 });
        assert_eq!(r[0].dedupe_key.as_deref(), Some("m1:r-m1"));
        assert_eq!(r[0].session_id, "s1");
        // user lines, synthetic models and lines without usage carry nothing
        assert!(parse_claude_line(r#"{"type":"user","message":{"usage":{}}}"#).is_empty());
        assert!(parse_claude_line(&claude_line("m2", "2026-12-08T10:00:00Z", "<synthetic>", 1, 1, 0)).is_empty());
        assert!(parse_claude_line("not json").is_empty());
    }

    #[test]
    fn claude_advisor_iterations_are_own_records() {
        let line = serde_json::json!({
            "type": "assistant", "timestamp": "2026-12-08T10:00:00Z", "requestId": "r",
            "message": {"id": "m", "model": "claude-opus-4-5", "usage": {"input_tokens": 1, "output_tokens": 2,
              "iterations": [{"type": "advisor_message", "model": "claude-haiku-4-5", "input_tokens": 7, "output_tokens": 3}]}}
        })
        .to_string();
        let r = parse_claude_line(&line);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].model, "claude-haiku-4-5");
        assert_eq!(r[1].totals.uncached_input, 7);
        assert_eq!(r[1].dedupe_key.as_deref(), Some("m:r:advisor:0"));
    }

    #[test]
    fn repeated_claude_blocks_merge_to_the_maximum() {
        let text = [
            claude_line("m1", "2026-12-08T10:00:00Z", "claude-sonnet-4-5", 100, 5, 0),
            claude_line("m1", "2026-12-08T10:00:01Z", "claude-sonnet-4-5", 100, 50, 0),
            r#"{"type":"user","message":{"content":"hi"}}"#.to_string(),
        ]
        .join("\n");
        let (records, _) = parse_transcript(Provider::Claude, &text);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].totals.output, 50);
        assert_eq!(records[0].timestamp_ms, DateTime::parse_from_rfc3339("2026-12-08T10:00:00Z").unwrap().timestamp_millis());
    }

    fn codex_lines() -> String {
        [
            r#"{"type":"session_meta","timestamp":"2026-12-08T09:00:00Z","payload":{"id":"cx1"}}"#,
            r#"{"type":"event_msg","timestamp":"2026-12-08T09:00:01Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"output_tokens":1,"total_tokens":11}}}}"#,
            r#"{"type":"turn_context","timestamp":"2026-12-08T09:00:02Z","payload":{"model":"gpt-5"}}"#,
            r#"{"type":"event_msg","timestamp":"2026-12-08T09:00:03Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120},"total_token_usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120}}}}"#,
            // the same counters again: a re-emission, not a new request
            r#"{"type":"event_msg","timestamp":"2026-12-08T09:00:04Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120},"total_token_usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":20,"reasoning_output_tokens":5,"total_tokens":120}}}}"#,
            r#"{"type":"event_msg","timestamp":"2026-12-08T09:00:05Z","payload":{"type":"thread_settings_applied","thread_settings":{"service_tier":"priority"}}}"#,
            r#"{"type":"event_msg","timestamp":"2026-12-08T09:00:06Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":50,"output_tokens":10,"total_tokens":60},"total_token_usage":{"input_tokens":150,"cached_input_tokens":40,"output_tokens":30,"reasoning_output_tokens":5,"total_tokens":180}}}}"#,
        ]
        .join("\n")
    }

    #[test]
    fn parses_codex_token_counts_with_carried_model_and_tier() {
        let (records, malformed) = parse_transcript(Provider::Codex, &codex_lines());
        assert!(malformed.is_empty());
        // the count before any turn_context has no model and is dropped; the re-emission too
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].model, "gpt-5");
        assert_eq!(records[0].session_id, "cx1");
        assert_eq!(records[0].totals, Totals { uncached_input: 60, cached_input: 40, cache_creation: 0, output: 20, reasoning: 5 });
        assert_eq!(records[0].speed, Speed::Standard);
        assert_eq!(records[1].speed, Speed::Fast);
        assert_eq!(records[1].totals.uncached_input, 50);
    }

    #[test]
    fn codex_request_ledger_wins_over_snapshots() {
        let text = [
            r#"{"type":"session_meta","timestamp":"2026-12-08T09:00:00Z","payload":{"id":"cx2"}}"#,
            r#"{"type":"turn_context","timestamp":"2026-12-08T09:00:01Z","payload":{"model":"gpt-5"}}"#,
            r#"{"type":"token_usage_record","timestamp":"2026-12-08T09:00:02Z","payload":{"response_id":"resp1","usage":{"input_tokens":30,"output_tokens":3}}}"#,
            r#"{"type":"event_msg","timestamp":"2026-12-08T09:00:03Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":30,"output_tokens":3,"total_tokens":33},"total_token_usage":{"input_tokens":30,"output_tokens":3,"total_tokens":33}}}}"#,
        ]
        .join("\n");
        let (records, _) = parse_transcript(Provider::Codex, &text);
        assert_eq!(records.len(), 1);
        assert!(records[0].dedupe_key.as_deref().unwrap().contains("resp1"));
    }

    #[test]
    fn codex_fork_copies_are_not_billed_again() {
        let text = [
            r#"{"type":"session_meta","timestamp":"2026-12-08T09:00:00.000Z","payload":{"id":"child","forked_from_id":"parent"}}"#,
            r#"{"type":"turn_context","timestamp":"2026-12-08T09:00:00.010Z","payload":{"model":"gpt-5"}}"#,
            r#"{"type":"event_msg","timestamp":"2026-12-08T09:00:00.020Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"output_tokens":1,"total_tokens":11},"total_token_usage":{"input_tokens":10,"output_tokens":1,"total_tokens":11}}}}"#,
            r#"{"type":"event_msg","timestamp":"2026-12-08T09:00:09Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":5,"output_tokens":2,"total_tokens":7},"total_token_usage":{"input_tokens":15,"output_tokens":3,"total_tokens":18}}}}"#,
        ]
        .join("\n");
        let (records, _) = parse_transcript(Provider::Codex, &text);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].totals.uncached_input, 5);
    }

    #[test]
    fn codex_inconsistent_totals_are_malformed() {
        let text = [
            r#"{"type":"turn_context","timestamp":"2026-12-08T09:00:01Z","payload":{"model":"gpt-5"}}"#,
            r#"{"type":"event_msg","timestamp":"2026-12-08T09:00:02Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"output_tokens":1,"total_tokens":99}}}}"#,
        ]
        .join("\n");
        let (records, malformed) = parse_transcript(Provider::Codex, &text);
        assert!(records.is_empty());
        assert_eq!(malformed.len(), 1);
    }

    #[test]
    fn rate_table_reads_cache_rates_aliases_and_tiers() {
        let doc = serde_json::json!({
            "m-basic": {"input_cost_per_token": 1e-6, "output_cost_per_token": 2e-6},
            "openai/vendor-x": {"input_cost_per_token": 3e-6, "output_cost_per_token": 4e-6},
            "reseller/vendor-x": {"input_cost_per_token": 9e-6, "output_cost_per_token": 9e-6},
            "m-tier": {"input_cost_per_token": 1e-6, "output_cost_per_token": 2e-6, "cache_read_input_token_cost": 1e-7,
                       "input_cost_per_token_above_200k_tokens": 2e-6, "output_cost_per_token_above_200k_tokens": 3e-6},
            "m-fast": {"input_cost_per_token": 1e-6, "output_cost_per_token": 2e-6, "provider_specific_entry": {"fast": 2.0}},
            "broken": {"input_cost_per_token": 1e-6}
        });
        let t = parse_rate_table(&doc);
        assert!(!t.contains_key("broken"));
        let basic = &t["m-basic"].base.standard;
        assert_eq!(basic.cache_read, 1e-6); // falls back to input
        assert_eq!(t["vendor-x"].base.standard.input, 3e-6); // first-party alias wins
        assert_eq!(t["m-tier"].context_tiers[0].0, 200_000);
        assert_eq!(t["m-tier"].context_tiers[0].1.standard.cache_read, 2e-7); // scaled like the base
        assert_eq!(t["m-fast"].base.fast.unwrap().input, 2e-6);
        assert!(lookup_rate(&t, "M-Basic[1m]").is_some());
        assert!(lookup_rate(&t, "sonnet").is_none());
    }

    #[test]
    fn prices_records_by_category_with_savings_and_reported_cost() {
        let doc = serde_json::json!({"m": {"input_cost_per_token": 1e-6, "output_cost_per_token": 4e-6, "cache_read_input_token_cost": 1e-7, "cache_creation_input_token_cost": 2e-6}});
        let t = parse_rate_table(&doc);
        let mut r = UsageRecord {
            provider: Provider::Claude,
            timestamp_ms: 0,
            model: "m".into(),
            session_id: String::new(),
            totals: Totals { uncached_input: 1_000_000, cached_input: 1_000_000, cache_creation: 1_000_000, output: 1_000_000, reasoning: 0 },
            cache_creation_1h: 0,
            reported_cost_usd: None,
            speed: Speed::Standard,
            dedupe_key: None,
        };
        let p = price(&t, &r);
        assert_eq!(p.source, CostSource::ModelPriced);
        assert!((p.cost_usd - (1. + 0.1 + 2. + 4.)).abs() < 1e-9);
        assert!((p.cache_savings_usd - 0.9).abs() < 1e-9);
        r.reported_cost_usd = Some(3.55);
        let p = price(&t, &r);
        assert_eq!(p.source, CostSource::ProviderReported);
        assert!((p.cost_usd - 3.55).abs() < 1e-9);
        assert!((p.category.unwrap().sum() - 3.55).abs() < 1e-9);
        r.model = "unknown-model".into();
        r.reported_cost_usd = None;
        assert_eq!(price(&t, &r).source, CostSource::Unpriced);
    }

    #[test]
    fn snapshot_prices_current_models() {
        let t = snapshot_rates();
        assert!(t.len() > 10);
        assert!(lookup_rate(t, "claude-sonnet-4-5").is_some());
        assert!(lookup_rate(t, "claude-opus-4-5").is_some());
    }

    #[test]
    fn aggregates_per_day_provider_and_model_with_cross_file_dedupe() {
        let rates = parse_rate_table(&serde_json::json!({"claude-a": {"input_cost_per_token": 1e-6, "output_cost_per_token": 1e-6}}));
        let w = day_window("2026-12-08", 7);
        let a = [claude_line("m1", &local_ts("2026-12-08", 10), "claude-a", 1000, 0, 0), claude_line("m2", &local_ts("2026-12-07", 10), "claude-a", 500, 0, 0)].join("\n");
        // a resumed transcript copies m1 (with more output) and adds an old, out-of-window record
        let b = [claude_line("m1", &local_ts("2026-12-08", 10), "claude-a", 1000, 200, 0), claude_line("m3", &local_ts("2026-11-01", 10), "claude-a", 9, 0, 0)].join("\n");
        let (ra, _) = parse_transcript(Provider::Claude, &a);
        let (rb, _) = parse_transcript(Provider::Claude, &b);
        let report = aggregate_files(&[(&ra, &[]), (&rb, &[])], &w, &rates);
        assert_eq!(report.periods.len(), 7);
        assert_eq!(report.periods[6].tokens, 1200);
        assert_eq!(report.periods[5].tokens, 500);
        assert_eq!(report.total_tokens(), 1700);
        assert!((report.cost_usd - 0.0017).abs() < 1e-12);
        assert_eq!(report.models.len(), 1);
        assert_eq!(report.sessions, 1);
        let claude = report.providers.iter().find(|p| p.provider == Provider::Claude).unwrap();
        assert!((claude.cost_share - 1.).abs() < 1e-12);
        assert_eq!(report.active_providers(true).len(), 1);
    }

    #[test]
    fn hourly_window_buckets_by_hour() {
        let now = DateTime::parse_from_rfc3339("2026-12-08T12:30:00Z").unwrap().timestamp_millis();
        let w = make_window(1, now);
        assert_eq!(w.periods(), 24);
        assert_eq!(w.period_of(now - 1), Some(23));
        assert_eq!(w.period_of(now - 24 * HOUR_MS - 60_000), None);
        let w7 = make_window(7, now);
        assert_eq!(w7.periods(), 7);
        assert_eq!(w7.period_of(now), Some(6));
    }

    #[test]
    fn formats_like_the_electron_page() {
        assert_eq!(format_usd(1234.567), "1.234,57 $");
        assert_eq!(format_usd(0.), "0,00 $");
        assert_eq!(format_eur(100.), "≈ 86,00 €");
        assert_eq!(format_tokens(999), "999");
        assert_eq!(format_tokens(1500), "1,5K");
        assert_eq!(format_tokens(999_999), "1M");
        assert_eq!(format_tokens(12_345_678), "12,3M");
        assert_eq!(format_percent(0.125), "12,5 %");
        assert_eq!(format_percent(0.0001), "<0,1 %");
        assert_eq!(sessions_label(1), "1 Sitzung");
        assert_eq!(day_short(NaiveDate::from_ymd_opt(2026, 12, 8).unwrap()), "8. Dez.");
        let (max, ticks) = nice_scale(7.3, 4);
        assert_eq!(max, 8.);
        assert_eq!(ticks, vec![0., 2., 4., 6., 8.]);
    }

    #[test]
    fn scanner_reads_folders_and_caches_files() {
        let dir = std::env::temp_dir().join(format!("mp-usage-test-{}", std::process::id()));
        let sub = dir.join("proj");
        std::fs::create_dir_all(&sub).unwrap();
        let now = crate::time::now_ms();
        let ts = Local.timestamp_millis_opt(now - 60_000).unwrap().to_rfc3339();
        std::fs::write(sub.join("a.jsonl"), claude_line("m1", &ts, "claude-sonnet-4-5", 10, 5, 0)).unwrap();
        std::fs::write(sub.join("ignored.txt"), "x").unwrap();
        let sources = [Source { provider: Provider::Claude, dir: dir.clone() }];
        let mut sc = Scanner::new();
        let w = make_window(7, now);
        let r = sc.scan(&sources, &w, snapshot_rates());
        assert_eq!(r.total_tokens(), 15);
        assert!(r.cost_usd > 0.);
        let r2 = sc.scan(&sources, &w, snapshot_rates());
        assert_eq!(r2.total_tokens(), 15);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
