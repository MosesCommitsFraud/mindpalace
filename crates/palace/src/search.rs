//! Local retrieval for "Fragen" (port of src/renderer/lib/search.ts, retrieval part): German-aware tokenizer and
//! stemmer, BM25 and the chat context builder.

use crate::markdown::TopicIndex;
use crate::model::{Entry, EntryKind, MindpalaceData};
use chrono::{Datelike, Local, NaiveDate, TimeZone};
use std::collections::{HashMap, HashSet};

/* ---------------- text normalisation ---------------- */

/// Lowercase, fold umlauts (ä→ae, ö→oe, ü→ue, ß→ss) and strip other diacritics.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            'á' | 'à' | 'â' | 'ã' | 'å' => out.push('a'),
            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
            'í' | 'ì' | 'î' | 'ï' => out.push('i'),
            'ó' | 'ò' | 'ô' | 'õ' => out.push('o'),
            'ú' | 'ù' | 'û' => out.push('u'),
            'ç' => out.push('c'),
            'ñ' => out.push('n'),
            'ý' | 'ÿ' => out.push('y'),
            '\u{0300}'..='\u{036f}' => {}
            c => out.push(c),
        }
    }
    out
}

const STOPWORDS: &str = "aber alle alles als also am an auch auf aus bei bin bis bist da damit dann das dass dein deine dem den der des dessen die dies diese dieser dieses doch dort du durch ein eine einem einen einer eines er es etwas euch fuer gibt hab habe haben hat hatte hier ich ihm ihn ihr ihre im in ist ja jede jeder jetzt kann kein keine man mehr mein meine mich mir mit muss nach nicht noch nur ob oder ohne sein seine sich sie sind so soll sollte ueber um und uns unser unter vom von vor war waren was weil welche wenn wer werden wie wieder wir wird wo wurde zu zum zur zwischen fasse zusammen bitte zeige zeig gib sag sage welcher welches wann warum wieso gerade eigentlich mal \
    the and or but if then than that this these those is are was were be been being do does did have has had can could should would will shall may might must not no yes of in on at by for from to with without about into over under between as it its he she they them their his her we us our you your me my what which who whom whose when where why how all any some more most please show give tell list summarize summarise";

fn stopwords() -> &'static HashSet<&'static str> {
    static S: std::sync::OnceLock<HashSet<&'static str>> = std::sync::OnceLock::new();
    S.get_or_init(|| STOPWORDS.split_whitespace().collect())
}

const SUFFIXES: [&str; 11] = ["ungen", "ung", "ern", "em", "er", "en", "es", "nd", "e", "s", "n"];

/// Very small German stemmer: strips one common inflection suffix, keeps at least 4 chars.
pub fn stem(token: &str) -> String {
    if token.chars().count() <= 4 || token.chars().any(|c| c.is_ascii_digit()) {
        return token.to_string();
    }
    for s in SUFFIXES {
        if token.ends_with(s) && token.len() - s.len() >= 4 {
            return token[..token.len() - s.len()].to_string();
        }
    }
    token.to_string()
}

/// Folded words (split on everything but a-z / 0-9).
fn words(folded: &str) -> impl Iterator<Item = &str> {
    folded.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit())).filter(|w| !w.is_empty())
}

/// Folded, stop-word-free, stemmed tokens.
pub fn tokenize(text: &str) -> Vec<String> {
    let f = fold(text);
    words(&f).filter(|w| w.len() >= 2 && !stopwords().contains(w)).map(stem).collect()
}

/* ---------------- BM25 ---------------- */

pub struct Bm25 {
    docs: Vec<(String, HashMap<String, f64>, f64)>,
    df: HashMap<String, f64>,
    avgdl: f64,
    k1: f64,
    b: f64,
    pub n: usize,
}

impl Bm25 {
    pub fn new(docs: Vec<(String, Vec<String>)>) -> Self {
        let mut df: HashMap<String, f64> = HashMap::new();
        let mut total = 0.;
        let mut out = vec![];
        for (id, tokens) in docs {
            let mut m: HashMap<String, f64> = HashMap::new();
            for t in &tokens {
                *m.entry(t.clone()).or_default() += 1.;
            }
            total += tokens.len() as f64;
            for t in m.keys() {
                *df.entry(t.clone()).or_default() += 1.;
            }
            out.push((id, m, tokens.len() as f64));
        }
        let n = out.len();
        Self { docs: out, df, avgdl: if n > 0 { (total / n as f64).max(1.) } else { 1. }, k1: 1.2, b: 0.75, n }
    }

    pub fn idf(&self, term: &str) -> f64 {
        let df = self.df.get(term).copied().unwrap_or(0.);
        (1. + (self.n as f64 - df + 0.5) / (df + 0.5)).ln()
    }

    /// Query terms plus vocabulary terms that contain them (German compounds: "tests" finds "regressionstest"),
    /// the latter at half weight.
    pub fn expand(&self, query: &[String]) -> Vec<(String, f64)> {
        let mut out: Vec<(String, f64)> = vec![];
        let set = |t: &str, w: f64, out: &mut Vec<(String, f64)>| match out.iter_mut().find(|(x, _)| x == t) {
            Some((_, v)) => *v = v.max(w),
            None => out.push((t.to_string(), w)),
        };
        for q in query {
            set(q, 1., &mut out);
            if q.len() < 4 {
                continue;
            }
            for v in self.df.keys() {
                if v != q && v.contains(q.as_str()) {
                    set(v, 0.5, &mut out);
                }
            }
        }
        out
    }

    /// Scores for all docs with score > 0, best first.
    pub fn search(&self, query: &[String]) -> Vec<(String, f64)> {
        let terms = self.expand(query);
        let mut res = vec![];
        for (id, m, dl) in &self.docs {
            let mut s = 0.;
            for (t, w) in &terms {
                let Some(f) = m.get(t) else { continue };
                s += w * self.idf(t) * ((f * (self.k1 + 1.)) / (f + self.k1 * (1. - self.b + (self.b * dl) / self.avgdl)));
            }
            if s > 0. {
                res.push((id.clone(), s));
            }
        }
        res.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        res
    }
}

/// Entry as BM25 document: title ×3, topic path ×2, assignee ×2, body/bullets/subtasks ×1.
pub fn entry_tokens(e: &Entry, idx: &TopicIndex) -> Vec<String> {
    let title = tokenize(&e.title);
    let path = e.topic_id.as_deref().map(|t| tokenize(&idx.path_label(Some(t)))).unwrap_or_default();
    let who: Vec<String> = e.who().iter().map(|a| fold(a)).collect();
    let mut out = vec![];
    for _ in 0..3 {
        out.extend(title.iter().cloned());
    }
    for _ in 0..2 {
        out.extend(path.iter().cloned());
    }
    for _ in 0..2 {
        out.extend(who.iter().cloned());
    }
    out.extend(tokenize(&e.body));
    for b in &e.bullets {
        out.extend(tokenize(b));
    }
    for s in &e.subtasks {
        out.extend(tokenize(&s.text));
    }
    out
}

/* ---------------- chat context ---------------- */

/// ~3.5 characters per token for German text (conservative).
pub fn estimate_tokens(text: &str) -> usize {
    (text.chars().count() as f64 / 3.5).ceil() as usize
}

fn date_of(ms: i64) -> NaiveDate {
    Local.timestamp_millis_opt(ms).single().map(|t| t.date_naive()).unwrap_or_default()
}

fn iso(ms: i64) -> String {
    date_of(ms).format("%Y-%m-%d").to_string()
}

const WEEKDAYS: [&str; 7] = ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];

fn weekday(d: NaiveDate) -> &'static str {
    WEEKDAYS[d.weekday().num_days_from_sunday() as usize]
}

/// DATE_RE of search.ts on folded words.
fn is_date_question(folded: &str) -> bool {
    const EXACT: [&str; 15] = ["bis", "wann", "heute", "morgen", "uebermorgen", "wochenende", "montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag", "datum", "bald"];
    const EXACT_EN: [&str; 14] = ["when", "today", "tomorrow", "weekend", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "date", "soon", "until"];
    const PREFIX: [&str; 12] = ["faellig", "frist", "deadline", "termin", "woche", "ueberfaellig", "monat", "due", "overdue", "appointment", "week", "month"];
    words(folded).any(|w| EXACT.contains(&w) || EXACT_EN.contains(&w) || w == "demnaechst" || PREFIX.iter().any(|p| w.starts_with(p)))
}

/// OPEN_RE of search.ts on folded words.
fn is_open_question(folded: &str) -> bool {
    let ws: Vec<&str> = words(folded).collect();
    ws.iter().any(|w| w.starts_with("offen") || w.starts_with("erledig") || w.starts_with("dringend") || matches!(*w, "todo" | "todos" | "aufgabe" | "aufgaben" | "open" | "done" | "finished" | "completed" | "urgent" | "task" | "tasks"))
        || ws.windows(2).any(|p| (p[0] == "zu" && p[1] == "tun") || (p[0] == "to" && (p[1] == "do" || p[1] == "dos")))
}

/// search.ts recencyWindow: "seit gestern", "letzte Woche", "diesen Monat" → days.
fn recency_window(q: &str) -> Option<i64> {
    let f = fold(q);
    if f.contains("gestern") || f.contains("yesterday") {
        return Some(2);
    }
    let ws: Vec<&str> = words(&f).collect();
    let lead = |w: &str| w == "seit" || w.starts_with("letzte") || w.starts_with("vergangene") || w.starts_with("diese") || matches!(w, "since" | "last" | "past" | "this");
    let pair = |second: &str| ws.windows(2).any(|p| lead(p[0]) && p[1].starts_with(second));
    if pair("woche") || pair("week") || ws.iter().any(|w| matches!(*w, "recent" | "recently" | "lately")) || f.contains("neulich") || f.contains("kuerzlich") || f.contains("zuletzt") || ws.windows(2).any(|p| p[0].starts_with("neu") && p[1].starts_with("eintraeg")) {
        return Some(8);
    }
    if pair("monat") || pair("month") {
        return Some(31);
    }
    None
}

fn due_label(due: &str, today: NaiveDate) -> String {
    let Ok(d) = NaiveDate::parse_from_str(due, "%Y-%m-%d") else { return due.to_string() };
    let n = (d - today).num_days();
    match n {
        0 => format!("{due}, heute"),
        1 => format!("{due}, morgen"),
        n if n < 0 => format!("{due}, {} T. überfällig", -n),
        n => format!("{due}, {}, in {n} T.", weekday(d)),
    }
}

fn fact_line(e: &Entry, idx: &TopicIndex, today: NaiveDate) -> String {
    let task = e.kind == EntryKind::Aufgabe;
    let bits: Vec<String> = [
        Some(if task { if e.done { "erledigt" } else { "offen" } } else { "Gedanke" }.to_string()),
        (e.urgent && !e.done).then(|| "dringend".to_string()),
        e.due.as_deref().filter(|d| !d.is_empty()).map(|d| format!("fällig {}", due_label(d, today))),
        (!e.who().is_empty()).then(|| e.who().iter().map(|a| format!("@{a}")).collect::<Vec<_>>().join(" ")),
        e.archived.then(|| "archiviert".to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();
    format!("- [[{}]] {} ({}) — {}", e.id, e.title, bits.join(", "), idx.path_label(e.topic_id.as_deref()))
}

fn entry_block(e: &Entry, idx: &TopicIndex, today: NaiveDate) -> String {
    let mut lines = vec![fact_line(e, idx, today)];
    let done = match (e.done, e.done_at) {
        (true, Some(at)) => format!(", erledigt {}", iso(at)),
        _ => String::new(),
    };
    lines.push(format!("  erstellt {}, geändert {}{done}", iso(e.created_at), iso(e.updated_at)));
    if !e.body.is_empty() {
        let flat: Vec<&str> = e.body.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        lines.push(format!("  {}", flat.join(" ")));
    }
    for b in &e.bullets {
        lines.push(format!("  • {b}"));
    }
    for s in &e.subtasks {
        lines.push(format!("  {} {}", if s.done { "☑" } else { "☐" }, s.text));
    }
    lines.join("\n")
}

pub struct ChatContext {
    pub text: String,
    /// Entries whose details or facts are in the context.
    pub entry_ids: Vec<String>,
    pub tokens: usize,
}

pub struct ContextOptions<'a> {
    pub include_archive: bool,
    pub max_tokens: usize,
    pub now_ms: i64,
    /// Previous questions of the chat (follow-ups inherit their terms).
    pub history: &'a str,
    /// Entries the user attached to the chat.
    pub pinned: &'a [String],
}

impl Default for ContextOptions<'_> {
    fn default() -> Self {
        Self { include_archive: false, max_tokens: 12_000, now_ms: crate::time::now_ms(), history: "", pinned: &[] }
    }
}

struct Acc {
    parts: Vec<String>,
    ids: Vec<String>,
    used: usize,
    max: usize,
}

impl Acc {
    fn push(&mut self, text: String, entry_ids: &[String]) -> bool {
        let t = estimate_tokens(&text) + 1;
        if self.used + t > self.max {
            return false;
        }
        self.parts.push(text);
        self.used += t;
        for id in entry_ids {
            if !self.ids.contains(id) {
                self.ids.push(id.clone());
            }
        }
        true
    }
}

/// Insertion-ordered score map (JS Map semantics: ties keep the order ids were first scored).
#[derive(Default)]
struct Scores {
    order: Vec<String>,
    val: HashMap<String, f64>,
}

impl Scores {
    fn add(&mut self, id: &str, v: f64) {
        match self.val.get_mut(id) {
            Some(x) => *x += v,
            None => {
                self.order.push(id.to_string());
                self.val.insert(id.to_string(), v);
            }
        }
    }
}

/// Builds the retrieval context for a question: structured facts (due dates, assignees, urgent), summaries of
/// mentioned topics and the best-ranked entries, capped at `max_tokens`.
pub fn build_chat_context(question: &str, data: &MindpalaceData, opts: &ContextOptions) -> ChatContext {
    let today = date_of(opts.now_ms);
    let max_tokens = opts.max_tokens;
    let idx = TopicIndex::new(&data.topics);
    let pool: Vec<&Entry> = data.entries.iter().filter(|e| opts.include_archive || (!e.archived && !idx.is_archived(e.topic_id.as_deref()))).collect();
    let by_id: HashMap<&str, &Entry> = pool.iter().map(|e| (e.id.as_str(), *e)).collect();
    let q_tokens = tokenize(question);
    let hist_tokens = tokenize(opts.history);
    let fq = fold(question);
    let qwords: HashSet<&str> = words(&fq).collect();

    // "was muss ich …", "meine Aufgaben": the user's own code
    let me_asked = ["ich", "mir", "mich", "meine", "meinen", "mein"].iter().any(|w| qwords.contains(*w));
    let assignee_hits: Vec<&String> =
        data.assignees.iter().filter(|a| qwords.contains(fold(a).as_str()) || (me_asked && data.me.as_ref() == Some(*a))).collect();
    let topic_hits: Vec<&crate::model::Topic> = data
        .topics
        .iter()
        .filter(|t| {
            if !opts.include_archive && idx.is_archived(Some(&t.id)) {
                return false;
            }
            let n = fold(&t.name);
            let n = n.trim();
            if n.len() < 2 {
                return false;
            }
            let nw: Vec<&str> = words(n).collect();
            !nw.is_empty() && nw.iter().all(|w| qwords.contains(w) || qwords.contains(stem(w).as_str()) || qwords.iter().any(|x| stem(x) == stem(w)))
        })
        .collect();
    let mut topic_entry_ids: Vec<String> = vec![];
    for t in &topic_hits {
        let ids: HashSet<String> = data.subtree_ids(&t.id).into_iter().collect();
        for e in &pool {
            if e.topic_id.as_ref().is_some_and(|x| ids.contains(x)) && !topic_entry_ids.contains(&e.id) {
                topic_entry_ids.push(e.id.clone());
            }
        }
    }
    let date_q = is_date_question(&fq);
    let open_q = is_open_question(&fq);
    let since = recency_window(question).map(|d| opts.now_ms - d * 86_400_000);

    let bm = Bm25::new(pool.iter().map(|e| (e.id.clone(), entry_tokens(e, &idx))).collect());
    let mut query = q_tokens.clone();
    query.extend(hist_tokens.into_iter().take(20));
    let ranked = bm.search(&query);
    let top = ranked.first().map(|r| r.1).unwrap_or(1.);
    let mut score = Scores::default();
    for (id, s) in &ranked {
        score.add(id, s / top);
    }
    for id in &topic_entry_ids {
        score.add(id, 1.);
    }
    for e in &pool {
        if e.who().iter().any(|a| assignee_hits.contains(&a)) {
            score.add(&e.id, 0.8);
        }
        if since.is_some_and(|s| e.created_at.max(e.updated_at) >= s) {
            score.add(&e.id, 0.6);
        }
        if (date_q || open_q) && e.is_task() && !e.done && (e.due.is_some() || e.urgent) {
            score.add(&e.id, 0.3);
        }
    }
    // Nothing matched at all: open tasks by urgency/due, then recent thoughts.
    if score.order.is_empty() {
        for e in &pool {
            let s = if e.is_task() && !e.done {
                0.5 + if e.urgent { 0.3 } else { 0. } + if e.due.is_some() { 0.2 } else { 0. }
            } else {
                0.1 + (1. - (opts.now_ms - e.updated_at) as f64 / (60. * 86_400_000.)).max(0.) * 0.3
            };
            score.add(&e.id, s);
        }
    }
    let mut ranked_ids: Vec<(usize, &String)> = score.order.iter().enumerate().collect();
    ranked_ids.sort_by(|a, b| score.val[b.1].partial_cmp(&score.val[a.1]).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0)));
    let order: Vec<&Entry> = ranked_ids.iter().filter_map(|(_, id)| by_id.get(id.as_str()).copied()).collect();

    let mut acc = Acc { parts: vec![], ids: vec![], used: 0, max: max_tokens };
    acc.push(
        format!(
            "Heute ist {}, der {}. {} Einträge{}, {} Themen.",
            weekday(today),
            today.format("%Y-%m-%d"),
            pool.len(),
            if opts.include_archive { " (inkl. Archiv)" } else { "" },
            data.topics.len()
        ),
        &[],
    );

    // Entries the user attached come first and in full, whatever the question says.
    let pinned: Vec<&Entry> = opts.pinned.iter().filter_map(|id| data.entries.iter().find(|e| &e.id == id)).collect();
    if !pinned.is_empty() {
        let mut block = vec!["## Vom Nutzer angehängte Einträge (darauf bezieht sich die Frage)".to_string()];
        block.extend(pinned.iter().map(|e| entry_block(e, &idx, today)));
        let pids: Vec<String> = pinned.iter().map(|e| e.id.clone()).collect();
        acc.push(block.join("\n\n"), &pids);
    }

    // Structured facts for date / assignee / open questions.
    if date_q || open_q || !assignee_hits.is_empty() || since.is_some() {
        let open: Vec<&Entry> = pool.iter().copied().filter(|e| e.is_task() && !e.done).collect();
        let in_scope = |e: &Entry| -> bool {
            (topic_entry_ids.is_empty() || topic_entry_ids.contains(&e.id)) && (assignee_hits.is_empty() || e.who().iter().any(|a| assignee_hits.contains(&a)))
        };
        fn scoped<'a>(list: Vec<&'a Entry>, f: &dyn Fn(&Entry) -> bool) -> Vec<&'a Entry> {
            list.into_iter().filter(|e| f(e)).collect()
        }
        let mut facts: Vec<String> = vec![];
        let mut with_due = scoped(open.iter().copied().filter(|e| e.due.is_some()).collect(), &in_scope);
        with_due.sort_by(|a, b| a.due.cmp(&b.due));
        if !with_due.is_empty() {
            facts.push("Offene Aufgaben mit Fälligkeit (nach Datum):".into());
            facts.extend(with_due.iter().take(60).map(|e| fact_line(e, &idx, today)));
        }
        let urgent = scoped(open.iter().copied().filter(|e| e.urgent && e.due.is_none()).collect(), &in_scope);
        if !urgent.is_empty() {
            facts.push("Dringend ohne Datum:".into());
            facts.extend(urgent.iter().take(30).map(|e| fact_line(e, &idx, today)));
        }
        if !assignee_hits.is_empty() {
            let mine = scoped(open.iter().copied().filter(|e| e.due.is_none() && !e.urgent).collect(), &in_scope);
            if !mine.is_empty() {
                facts.push(format!("Weitere offene Aufgaben von {}:", assignee_hits.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
                facts.extend(mine.iter().take(40).map(|e| fact_line(e, &idx, today)));
            }
        }
        if let Some(s) = since {
            let mut recent = scoped(pool.iter().copied().filter(|e| e.created_at.max(e.updated_at) >= s).collect(), &in_scope);
            recent.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            if !recent.is_empty() {
                facts.push(format!("Neu oder geändert seit {}:", iso(s)));
                facts.extend(recent.iter().take(40).map(|e| fact_line(e, &idx, today)));
            }
        }
        let counts = data.assignees.iter().map(|a| format!("{a}: {}", open.iter().filter(|e| e.has_assignee(a)).count())).collect::<Vec<_>>().join(", ");
        facts.push(format!(
            "Offene Aufgaben insgesamt je Bearbeiter (alle Themen): {}; ohne Bearbeiter: {}.",
            if counts.is_empty() { "–".to_string() } else { counts },
            open.iter().filter(|e| e.who().is_empty()).count()
        ));
        // Facts can be long: add line by line until their budget (40 %) is used.
        let budget = max_tokens * 2 / 5;
        let mut lines = vec!["## Fakten".to_string()];
        let mut t = 0;
        let mut fact_ids: Vec<String> = vec![];
        for l in facts {
            let lt = estimate_tokens(&l) + 1;
            if t + lt > budget {
                break;
            }
            if let Some(a) = l.find("[[")
                && let Some(b) = l[a..].find("]]")
            {
                fact_ids.push(l[a + 2..a + b].to_string());
            }
            lines.push(l);
            t += lt;
        }
        acc.push(lines.join("\n"), &fact_ids);
    }

    // Summaries of mentioned topics, plus the topics of the three best entries.
    let mut sum_topics: Vec<String> = topic_hits.iter().map(|t| t.id.clone()).collect();
    for e in order.iter().take(3) {
        for t in idx.path(e.topic_id.as_deref()) {
            if t.summary.is_some() && !sum_topics.contains(&t.id) {
                sum_topics.push(t.id.clone());
            }
        }
    }
    let summaries: Vec<String> = sum_topics
        .iter()
        .filter_map(|id| idx.by_id.get(id.as_str()))
        .filter_map(|t| t.summary.as_ref().map(|s| format!("### {} (Stand {})\n{}", idx.path_label(Some(&t.id)), iso(s.at), s.text)))
        .collect();
    if !summaries.is_empty() {
        let block = format!("## Themen-Zusammenfassungen\n{}", summaries.join("\n"));
        if !acc.push(block.clone(), &[]) {
            let room = ((max_tokens.saturating_sub(acc.used).saturating_sub(50)) as f64 * 3.5) as usize;
            acc.push(block.chars().take(room).collect(), &[]);
        }
    }

    // Entry details, best first, until the budget is used up.
    acc.push("## Einträge (relevanteste zuerst)".into(), &[]);
    for e in &order {
        if pinned.iter().any(|p| p.id == e.id) {
            continue;
        }
        if !acc.push(entry_block(e, &idx, today), std::slice::from_ref(&e.id)) && acc.used + 40 > max_tokens {
            // One that does not fit may be followed by smaller ones; stop once the budget is nearly used.
            break;
        }
    }
    let text = acc.parts.join("\n\n");
    let tokens = estimate_tokens(&text);
    ChatContext { text, entry_ids: acc.ids, tokens }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Subtask, Topic, TopicSummary};

    const D: i64 = 86_400_000;

    fn now() -> i64 {
        Local.with_ymd_and_hms(2026, 12, 7, 10, 0, 0).unwrap().timestamp_millis()
    }

    fn topic(id: &str, name: &str, parent: Option<&str>) -> Topic {
        Topic { id: id.into(), name: name.into(), parent_id: parent.map(Into::into), ..Default::default() }
    }

    fn entry(id: &str, kind: EntryKind, title: &str, topic: Option<&str>) -> Entry {
        Entry { id: id.into(), kind, title: title.into(), topic_id: topic.map(Into::into), created_at: now() - 20 * D, updated_at: now() - 20 * D, ..Default::default() }
    }

    fn sample() -> MindpalaceData {
        let mut nordwind = topic("t2", "Nordwind", Some("t1"));
        nordwind.summary = Some(TopicSummary { text: "Kern\nNordwind stellt das Datenmodell um.".into(), at: now() - D });
        let topics = vec![topic("t1", "Kundenprojekte", None), nordwind, topic("t3", "Vertrieb", None), topic("t4", "KI Chatbot", None), topic("t5", "TB2", Some("t4"))];
        let mut a = entry("e1", EntryKind::Aufgabe, "Angebot an Müller schicken", Some("t3"));
        a.due = Some("2026-12-11".into());
        a.body = "Das Angebot muss bis Freitag raus.".into();
        a.subtasks = vec![Subtask { id: "s1".into(), text: "Preise mit Jana klären".into(), done: true, ..Default::default() }];
        let mut b = entry("e2", EntryKind::Aufgabe, "Workshop-Termin mit Nordwind abstimmen", Some("t2"));
        b.assignee = Some("PN".into());
        let mut c = entry("e3", EntryKind::Gedanke, "Datenmodell auf Ereignisse umstellen", Some("t2"));
        c.body = "Ein ereignisbasiertes Modell vereinfacht Auswertungen.".into();
        let mut d = entry("e4", EntryKind::Aufgabe, "Testfälle für Tool-Aufrufe schreiben", Some("t5"));
        d.assignee = Some("TB2".into());
        d.due = Some("2026-12-09".into());
        let mut e = entry("e5", EntryKind::Gedanke, "Regressionstests vor jedem Release", Some("t5"));
        e.bullets = vec!["Stand: 40 Testfälle".into()];
        let mut f = entry("e6", EntryKind::Aufgabe, "Lizenzliste aktualisieren", Some("t1"));
        f.urgent = true;
        let mut g = entry("e7", EntryKind::Aufgabe, "Rechnung Rothaus prüfen", Some("t1"));
        g.done = true;
        MindpalaceData { topics, entries: vec![a, b, c, d, e, f, g], assignees: vec!["PN".into(), "TB2".into()], ..Default::default() }
    }

    fn opts() -> ContextOptions<'static> {
        ContextOptions { now_ms: now(), ..Default::default() }
    }

    #[test]
    fn fold_tokenize_stem() {
        assert_eq!(fold("Müller Straße Öl"), "mueller strasse oel");
        assert_eq!(tokenize("Was ist bei den Angeboten offen?"), vec!["angebot".to_string(), stem("offen")]);
        assert_eq!(stem("angebote"), stem("angebot"));
        assert_eq!(stem("tb2"), "tb2");
    }

    #[test]
    fn bm25_ranks_titles_and_compounds() {
        let bm = Bm25::new(vec![
            ("a".into(), tokenize("Angebot Angebot Angebot Müller")),
            ("b".into(), tokenize("Rechnung prüfen, Angebot erwähnt")),
            ("c".into(), tokenize("Regressionstests vor jedem Release")),
            ("d".into(), tokenize("Lizenzliste")),
        ]);
        let r = bm.search(&tokenize("Angebot"));
        assert_eq!(r.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), vec!["a", "b"]);
        assert!(r[0].1 > r[1].1);
        assert_eq!(bm.search(&tokenize("Tests"))[0].0, "c");
        assert!(bm.search(&tokenize("nichts passt")).is_empty());
    }

    #[test]
    fn context_pulls_topic_assignee_and_dates() {
        let data = sample();
        let nordwind = build_chat_context("Was ist bei Nordwind offen?", &data, &opts());
        assert!(nordwind.text.contains("Workshop-Termin mit Nordwind abstimmen"));
        assert!(nordwind.text.contains("Nordwind stellt das Datenmodell um"));
        let fr = build_chat_context("Wer hat was bis Freitag?", &data, &opts());
        assert!(fr.text.contains("## Fakten"));
        assert!(fr.text.lines().any(|l| l.contains("Testfälle für Tool-Aufrufe schreiben") && l.contains("fällig 2026-12-09")));
        assert!(fr.text.lines().any(|l| l.contains("Angebot an Müller schicken") && l.contains("fällig 2026-12-11, Freitag")));
        let who = build_chat_context("Was hat TB2 zu tun?", &data, &opts());
        assert!(who.text.contains("Weitere offene") || who.text.contains("Testfälle"));
        for id in &fr.entry_ids {
            assert!(data.entries.iter().any(|e| &e.id == id));
        }
    }

    #[test]
    fn context_excludes_archive_unless_asked() {
        let mut data = sample();
        let mut x = entry("e8", EntryKind::Gedanke, "Altes Angebot Konzept", None);
        x.archived = true;
        data.entries.push(x);
        assert!(!build_chat_context("Angebot Konzept", &data, &opts()).text.contains("Altes Angebot"));
        let with = ContextOptions { include_archive: true, ..opts() };
        assert!(build_chat_context("Angebot Konzept", &data, &with).text.contains("Altes Angebot"));
    }

    #[test]
    fn context_respects_token_cap() {
        let mut data = sample();
        let tids: Vec<String> = data.topics.iter().map(|t| t.id.clone()).collect();
        for i in 0..3000 {
            let mut e = entry(&format!("x{i}"), if i % 3 != 0 { EntryKind::Gedanke } else { EntryKind::Aufgabe }, &format!("Angebot Nummer {i} für Kunde {}", i % 50), Some(&tids[i % 5]));
            e.body = "Ein längerer Text über Angebote, Preise und Termine. ".repeat(4);
            if i % 3 == 0 {
                e.due = Some("2026-12-20".into());
            }
            data.entries.push(e);
        }
        for max in [2000, 12000] {
            let c = build_chat_context("Welche Angebote sind bis Freitag fällig?", &data, &ContextOptions { max_tokens: max, ..opts() });
            assert!(c.tokens <= max, "{} > {max}", c.tokens);
            assert!(c.tokens as f64 > max as f64 * 0.8, "context should use the budget ({})", c.tokens);
        }
    }

    #[test]
    fn recency_and_question_kinds() {
        assert_eq!(recency_window("Was ist seit gestern neu?"), Some(2));
        assert_eq!(recency_window("Was habe ich letzte Woche notiert?"), Some(8));
        assert_eq!(recency_window("Alles von diesem Monat"), Some(31));
        assert_eq!(recency_window("Was ist offen?"), None);
        assert!(is_date_question(&fold("Was ist überfällig?")));
        assert!(is_open_question(&fold("Welche To-dos gibt es?")));
        assert!(!is_open_question(&fold("Fasse Nordwind zusammen")));
    }
}
