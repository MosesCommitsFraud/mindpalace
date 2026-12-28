//! Prompts and JSON schemas for the AI tasks (port of src/renderer/lib/ai.ts).
//! Schemas are "strict" compatible (Codex/OpenAI): every property required, no additional props, no nulls.

use crate::model::{Entry, MindpalaceData};
use crate::time::Captured;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub fn formulate_schema() -> Value {
    let s = json!({ "type": "string" });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["entries"],
        "properties": {
            "entries": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["kind", "title", "body", "bullets", "topicPath", "due", "urgent", "subtasks", "assignee", "recurrence"],
                    "properties": {
                        "recurrence": s,
                        "kind": { "type": "string", "enum": ["gedanke", "aufgabe"] },
                        "title": s,
                        "body": s,
                        "bullets": { "type": "array", "items": s },
                        "topicPath": s,
                        "due": s,
                        "urgent": { "type": "boolean" },
                        "subtasks": { "type": "array", "items": s },
                        "assignee": s,
                    }
                }
            }
        }
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormulatedEntry {
    pub kind: String,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub bullets: Vec<String>,
    #[serde(default)]
    pub topic_path: String,
    #[serde(default)]
    pub due: String,
    #[serde(default)]
    pub urgent: bool,
    #[serde(default)]
    pub subtasks: Vec<String>,
    #[serde(default)]
    pub assignee: String,
    #[serde(default)]
    pub recurrence: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Formulated {
    pub entries: Vec<FormulatedEntry>,
}

/// The language the model writes in: the interface language (the instructions themselves stay German).
pub fn output_language() -> &'static str {
    tr!(
        "Sprache: Deutsch, sachlich, knapp.",
        "Sprache: Schreibe ALLE ausgegebenen Texte auf Englisch, sachlich, knapp, auch wenn Notiz oder Material deutsch sind. Die deutschen Beispiele hier zeigen nur die Form. Namen, Kürzel und vorhandene Themennamen bleiben, wie sie sind."
    )
}

fn style_rules() -> String {
    format!("Formulierungsregeln:\n- {}\n{STYLE_RULES}", output_language())
}

const STYLE_RULES: &str = "\
- Aufgaben werden IMMER allgemein formuliert: kein „ich“, „wir“, „du“, „mein“, „unser“. Titel und Unteraufgaben im Infinitiv (z. B. „Angebot an Müller schicken“). Beschreibung in 1–2 neutralen Sätzen (z. B. „Das Angebot muss bis Freitag raus.“).
- Gedanken ebenfalls sachlich und möglichst ohne Ich-Form.
- Hänge NIE den Themennamen oder ein Kürzel in Klammern an Titel oder Text an (also nicht „… (TB2)“).
- Keine Rückfragen und keine Platzhalter wie „noch unklar“ – formuliere das Bestmögliche aus dem, was da ist.
- Erfinde keine Fakten, Namen oder Zahlen.";

const RECURRENCE_RULE: &str = "- recurrence: Nur bei Aufgaben, die sich wiederholen. „täglich“/„jeden Tag“ → daily, „werktags“/„jeden Werktag“ → weekdays, „wöchentlich“/„jeden Montag“/„jede Woche“ → weekly, „alle zwei Wochen“ → weekly:2, „monatlich“/„jeden Monat“/„jeden 1.“ → monthly, „alle drei Monate“/„quartalsweise“ → monthly:3. Setze due dann auf das nächste Vorkommen (bei „jeden Montag“ der nächste Montag). Sonst leerer String.";

fn is_open_task(e: &Entry) -> bool {
    e.is_task() && !e.done && !e.archived
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() > n { format!("{}…", s.chars().take(n).collect::<String>()) } else { s.to_string() }
}

/// "EM = Erika Muster, auch „Eri“" – how the AI learns who is behind a code.
pub(crate) fn person_label(data: &MindpalaceData, code: &str) -> String {
    let Some(info) = data.assignee_info.get(code) else { return code.to_string() };
    let mut s = code.to_string();
    if !info.name.is_empty() {
        s.push_str(&format!(" = {}", info.name));
    }
    if !info.aliases.is_empty() {
        let a: Vec<String> = info.aliases.iter().map(|a| format!("„{a}“")).collect();
        s.push_str(&format!("{}auch {}", if info.name.is_empty() { " = " } else { ", " }, a.join(", ")));
    }
    s
}

fn topic_archived(data: &MindpalaceData, id: &str) -> bool {
    let mut cur = data.topic(id);
    let mut guard = 0;
    while let Some(t) = cur {
        if t.archived {
            return true;
        }
        cur = t.parent_id.as_deref().and_then(|p| data.topic(p));
        guard += 1;
        if guard > 64 {
            break;
        }
    }
    false
}

pub fn build_formulate_prompt(note: &str, data: &MindpalaceData, topic_id: Option<&str>, captured: Captured) -> String {
    build_formulate_prompt_with(note, data, topic_id, captured, None, None)
}

/// ai.ts buildFormulatePrompt with `importIntro` (replaces the intro) and `noteLabel` (imports: "Nachricht").
/// `captured` is when the note was written, not when it is sent: relative dates in it count from there.
pub fn build_formulate_prompt_with(note: &str, data: &MindpalaceData, topic_id: Option<&str>, captured: Captured, intro: Option<&str>, note_label: Option<&str>) -> String {
    let live: Vec<_> = data.topics.iter().filter(|t| !topic_archived(data, &t.id)).collect();
    let live_ids: HashSet<&str> = live.iter().map(|t| t.id.as_str()).collect();

    let mut by_recent: Vec<&Entry> = data.entries.iter().collect();
    by_recent.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    let mut recent: HashMap<&str, Vec<String>> = HashMap::new();
    for e in by_recent {
        let Some(t) = e.topic_id.as_deref() else { continue };
        if e.archived || !live_ids.contains(t) {
            continue;
        }
        let list = recent.entry(t).or_default();
        if list.len() < 3 {
            list.push(truncate(&e.title, 50));
        }
    }
    let mut topics: Vec<String> = live
        .iter()
        .map(|t| {
            let path = data.topic_path(&t.id);
            match recent.get(t.id.as_str()) {
                Some(h) if !h.is_empty() => format!("{path} ({})", h.join("; ")),
                _ => path,
            }
        })
        .collect();
    topics.sort_by_key(|t| t.to_lowercase());
    topics.truncate(250);

    let people: Vec<String> = data
        .assignees
        .iter()
        .map(|code| {
            let mut count: HashMap<&str, usize> = HashMap::new();
            for e in &data.entries {
                if e.has_assignee(code)
                    && let Some(t) = e.topic_id.as_deref()
                    && live_ids.contains(t)
                    && is_open_task(e)
                {
                    *count.entry(t).or_default() += 1;
                }
            }
            for t in &live {
                if t.default_assignee.as_deref() == Some(code.as_str()) {
                    *count.entry(t.id.as_str()).or_default() += 100;
                }
            }
            let mut where_: Vec<(&str, usize)> = count.into_iter().collect();
            where_.sort_by(|a, b| b.1.cmp(&a.1));
            let where_: Vec<String> = where_.iter().take(4).map(|(id, _)| data.topic_path(id)).collect();
            let label = person_label(data, code);
            if where_.is_empty() { label } else { format!("{label} (arbeitet in: {})", where_.join("; ")) }
        })
        .collect();

    let mut context = String::new();
    if let Some(tid) = topic_id {
        let ids = data.subtree_ids(tid);
        let open: Vec<String> = data
            .entries
            .iter()
            .filter(|e| e.topic_id.as_ref().is_some_and(|t| ids.contains(t)) && is_open_task(e))
            .take(30)
            .map(|e| match e.who_label() {
                a if !a.is_empty() => format!("- {} [{a}]", e.title),
                _ => format!("- {}", e.title),
            })
            .collect();
        let name = data.topic(tid).map(|t| t.name.as_str()).unwrap_or("");
        context = format!(
            "\nDie Notiz wird im Thema „{}“ geschrieben. Beziehe knappe Notizen wie „dringend erledigen“ auf dieses Thema selbst (z. B. Aufgabe „{name} dringend fertigstellen“). Verwende dieses Thema als topicPath, außer die Notiz gehört eindeutig woandershin.\nOffene Aufgaben in diesem Thema:\n{}\n",
            data.topic_path(tid),
            if open.is_empty() { "- (keine)".to_string() } else { open.join("\n") }
        );
    }

    let list = |v: &[String], empty: &str| if v.is_empty() { format!("- {empty}") } else { v.iter().map(|x| format!("- {x}")).collect::<Vec<_>>().join("\n") };

    let me_rule = match data.me.as_deref().filter(|m| !m.is_empty()) {
        Some(me) => format!("\n- Der Nutzer selbst hat das Kürzel {me}. Spricht die Notiz von „ich“, „mir“, „mich“ als Zuständigem („ich muss …“, „ich soll …“, „erinnere mich an …“, „@ich“), ist {me} der Bearbeiter (auch zusammen mit anderen)."),
        None => String::new(),
    };
    let style_rules = style_rules();
    format!(
        "{intro}

Heute ist {weekday}, der {today}.

Regeln für die Einträge:
- kind: „aufgabe“, wenn etwas zu tun ist, sonst „gedanke“.
- Lies die gesamte Notiz als freien Text, auch ohne Satzzeichen oder Zeilenumbrüche. Erzeuge für jeden unabhängig erledigbaren Auftrag und jeden eigenständigen Gedanken einen Eintrag in der genannten Reihenfolge. „Milch kaufen und morgen Jana anrufen dann noch die Rechnung bezahlen“ ergibt drei Aufgaben. Beachte Selbstkorrekturen und ignoriere Füllwörter.
- Fasse zusammengehörige Details und Teilschritte unter ihrem gemeinsamen Ziel zusammen. „Angebot erstellen und dafür vorher Preise mit Jana klären“ ergibt eine Aufgabe mit einer Unteraufgabe. „Brot und Milch kaufen“ ist ein Einkauf.
- Ordne Bearbeiter, Thema, Termin, Wiederholung und Dringlichkeit jeweils nur den betreffenden Einträgen zu. Übernimm gemeinsame Angaben für alle betroffenen Aufgaben.
- title: kurz, prägnant (max. ~60 Zeichen).
- body: Aufgaben 1–2 Sätze. Gedanken: ein Kernsatz; hat der Gedanke mehrere Aspekte, kommen die in bullets (Format „Stichwort: Inhalt“, z. B. „Offen: Rücksprache mit TB“). Einfache Gedanken: bullets leer.
- topicPath: passendes vorhandenes Thema als vollständiger Pfad mit „ › “ als Trenner. Passt keines, schlage ein neues vor (auch als Unterthema eines vorhandenen, z. B. „Vertrieb › Angebote“). Leer lassen nur, wenn wirklich nichts passt.
- due: Fälligkeitsdatum als YYYY-MM-DD, wenn ein Termin genannt wird (relative Angaben wie „freitag“, „morgen“, „nächste woche“ in echtes Datum umrechnen; „freitag“ = der nächste kommende Freitag). Sonst leerer String.
- urgent: true bei „dringend“, „asap“, „sofort“, „heute noch“, „!!“ o. ä. Nur für Aufgaben.
- assignee: Nur bei Aufgaben. Kürzel des Bearbeiters, wenn die Notiz eine Person aus „Bekannte Personen“ nennt – per Kürzel („@KP“, „KP soll …“, „von KP“) oder per Name („Erika muss noch …“, „Muster kümmert sich“, „bei Eri nachfragen“). Gib immer das Kürzel aus, GENAU so wie in der Liste, nie den Namen. Sind mehrere Personen gemeinsam zuständig („KP und Erika sollen …“), alle Kürzel mit Komma getrennt („KP, EM“). Sonst leer.{me_rule}
- Termine, Vorstellungen, Besuche, Präsentationen und Meetings, die jemand vorbereiten oder wahrnehmen muss, sind Aufgaben (z. B. „Produktvorstellung bei Kunde X“).
- subtasks: nur bei Aufgaben, sonst leer.
{RECURRENCE_RULE}

{style_rules}

Abgleich mit vorhandenen Themen und Personen (wichtig):
- Der Nutzer redet oft einfach frei drauflos (Diktat). Namen kommen dann falsch geschrieben, klein, getrennt oder lautschriftlich an: „Nortwind“/„Nord Wint“ kann „Nordwind“ sein, „TB 2“/„te be zwei“ ist „TB2“, „Schmidt“ kann „Schmitt“ sein. Ordne solche Wörter dem passenden vorhandenen Thema bzw. der vorhandenen Person zu, wenn die Ähnlichkeit klar ist.
- Prüfe JEDES Wort, das ein Kunde, Projekt, Produkt, Ort oder Kürzel sein könnte, gegen die Themen (samt Unterthemen und Stichworten) und gegen die Personen. Nennt die Notiz mehrere Themen (z. B. Kunde und Produkt), nimm das spezifischste – das, worum es inhaltlich geht.
- Ein Kürzel, das als Thema geführt wird, ist kein Bearbeiter – und umgekehrt. Die Listen unten sagen, was was ist.
- Vorhandenes Thema vor neuem Thema. Ein neues Thema nur, wenn wirklich nichts passt; dann möglichst als Unterthema eines vorhandenen.
- In Titel und Text die Schreibweise aus den Listen verwenden (also „Nordwind“, nicht „Nortwind“).

Vorhandene Themen (in Klammern: Titel der letzten Einträge darin):
{topics}

Bekannte Personen (Kürzel = Name, weitere Namen; in Klammern: Themen, in denen sie arbeiten):
{people}
{context}
{label}:
\"\"\"
{note}
\"\"\"",
        intro = intro.unwrap_or("Du bist der Assistent einer persönlichen Notiz-App („Mindpalace“). Der Nutzer tippt schnelle Stichworte oder diktiert. Deine Aufgabe: die Notiz ausformulieren und als Einträge strukturieren."),
        label = note_label.unwrap_or("Notiz des Nutzers"),
        weekday = captured.weekday(),
        today = captured.date_stamp(),
        topics = list(&topics, "(noch keine)"),
        people = list(&people, "(keine)"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_dates_count_from_the_capture() {
        let p = build_formulate_prompt("morgen anrufen", &MindpalaceData::default(), None, Captured::new(1_798_500_600_000, 60).unwrap());
        assert!(p.contains("Heute ist Dienstag, der 2026-12-29."));
    }

    #[test]
    fn prompt_names_people_and_paths() {
        let data = MindpalaceData::from_json(
            r#"{"topics":[{"id":"k","name":"Kunden"},{"id":"l","name":"Nordwind","parentId":"k"},{"id":"p","name":"Produkte","parentId":"l"}],
            "assignees":["EM"],"assigneeInfo":{"EM":{"name":"Erika Muster","aliases":["Eri"]}}}"#,
        )
        .unwrap();
        let p = build_formulate_prompt("Erika muss das Angebot schicken", &data, None, Captured::now());
        assert!(p.contains("EM = Erika Muster, auch „Eri“"), "{p}");
        assert!(p.contains("- Kunden › Nordwind › Produkte"));
    }
}

/// ai.ts SUMMARY_SCHEMA.
pub fn summary_schema() -> Value {
    let s = serde_json::json!({ "type": "string" });
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["text", "items"],
        "properties": {
            "text": s,
            "items": { "type": "array", "items": { "type": "object", "additionalProperties": false, "required": ["who", "when", "what"], "properties": { "who": s, "when": s, "what": s } } }
        }
    })
}

/// ai.ts buildEntriesSummaryPrompt: summary over any set of entries.
pub fn build_entries_summary_prompt(data: &MindpalaceData, what: &str, list: &[&crate::model::Entry]) -> String {
    let idx = crate::markdown::TopicIndex::new(&data.topics);
    let fmt = |e: &crate::model::Entry| {
        let state = if e.is_task() { if e.done { "erledigt" } else if e.urgent { "offen, dringend" } else { "offen" } } else { "Gedanke" };
        let mut s = format!("- [{state}] {}", e.title);
        if e.has_any_assignee() {
            s += &format!(" [{}]", e.who_label());
        }
        if let Some(d) = &e.due {
            s += &format!(" (fällig {d})");
        }
        s += &format!(" — Ort: {}", idx.path_label(e.topic_id.as_deref()));
        if !e.body.is_empty() {
            s += &format!("\n  {}", e.body);
        }
        for b in &e.bullets {
            s += &format!("\n  • {b}");
        }
        for st in &e.subtasks {
            s += &format!("\n  {} {}", if st.done { "☑" } else { "☐" }, st.text);
        }
        s
    };
    let entries = list.iter().map(|e| fmt(e)).collect::<Vec<_>>().join("\n");
    let style_rules = style_rules();
    format!(
        "Fasse {what} knapp zusammen. Unten stehen die Gedanken und Aufgaben dazu.
- text: 2 bis 4 Sätze Fließtext: wo es steht, was entschieden oder festgehalten ist (Zahlen, Termine), was als Nächstes ansteht. Keine Aufzählung.
- items: wer was zu tun hat: jede offene Aufgabe bzw. offene Unteraufgabe als eine Zeile, die zusammengehöriges bündelt. Erledigtes weglassen.
  - who: Kürzel des Bearbeiters genau wie in [ ] angegeben, sonst leerer String.
  - when: Fälligkeit als JJJJ-MM-TT, sonst leerer String. Nichts erfinden.
  - what: was konkret zu tun ist, im Infinitiv, max. ~70 Zeichen.
VERBOTEN: Einleitungen, Beschreibungen worum es im Thema geht oder was für Aufgaben das sind (also nicht „X bündelt Aufgaben rund um …“), Bewertungen, allgemeine Ratschläge.
Reiner Text ohne Markdown-Zeichen.
{style_rules}

Heute: {}
Einträge:
{}",
        crate::time::local_date_stamp(),
        if entries.is_empty() { "- (keine)".to_string() } else { entries }
    )
}

/// ai.ts buildSummaryPrompt: a topic with its subtopics.
pub fn build_summary_prompt(data: &MindpalaceData, topic_id: &str) -> String {
    let ids = data.subtree_ids(topic_id);
    let list: Vec<&crate::model::Entry> = data.entries.iter().filter(|e| !e.archived && e.topic_id.as_ref().is_some_and(|t| ids.contains(t))).collect();
    build_entries_summary_prompt(data, &format!("das Thema „{}“", data.topic_path(topic_id)), &list)
}

/// The stored summary text: the prose block, an empty line, then one "- who | YYYY-MM-DD | what" line per task.
/// (Older summaries had a "Wer · Wann · Was" header and a "Festgehalten" list; the view still reads those.)
pub fn summary_text(result: &Value) -> String {
    let clean = |x: &str| x.replace(['|', '\n'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let get = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let mut items: Vec<(String, String, String)> = result
        .get("items")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|i| {
                    let when = get(i, "when").trim().to_string();
                    let ok = when.len() == 10 && when.as_bytes()[4] == b'-' && when.as_bytes()[7] == b'-' && when.chars().filter(char::is_ascii_digit).count() == 8;
                    (clean(&get(i, "who")), if ok { when } else { String::new() }, clean(&get(i, "what")))
                })
                .filter(|(_, _, w)| !w.is_empty())
                .collect()
        })
        .unwrap_or_default();
    items.sort_by(|a, b| (if a.1.is_empty() { "9999" } else { &a.1 }).cmp(if b.1.is_empty() { "9999" } else { &b.1 }));
    // the prose; an answer in the older shape gets its facts as sentences
    let mut prose = result.get("text").and_then(Value::as_str).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    if prose.is_empty() {
        let facts: Vec<String> = result.get("facts").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(clean).filter(|f| !f.is_empty()).collect()).unwrap_or_default();
        prose = facts.join(" ");
    }
    let mut lines = vec![];
    if !prose.is_empty() {
        lines.push(prose);
    }
    if !items.is_empty() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.extend(items.into_iter().map(|(who, when, what)| format!("- {who} | {when} | {what}")));
    }
    lines.join("\n")
}

#[cfg(test)]
mod summary_tests {
    #[test]
    fn summary_text_sorts_by_date_and_drops_bad_dates() {
        let v = serde_json::json!({ "text": "Die Spesen  sind fast fertig.", "items": [
            { "who": "TB", "when": "", "what": "Später" },
            { "who": "NV", "when": "2026-12-09", "what": "Spesen | erstellen" },
            { "who": "", "when": "morgen", "what": "X" }
        ] });
        let t = super::summary_text(&v);
        assert_eq!(t, "Die Spesen sind fast fertig.\n\n- NV | 2026-12-09 | Spesen erstellen\n- TB |  | Später\n-  |  | X");
        // an answer in the older shape keeps its facts as prose
        let old = serde_json::json!({ "items": [], "facts": ["Budget 5k."] });
        assert_eq!(super::summary_text(&old), "Budget 5k.");
    }
}

/* ---------------- entry actions: Schritte, Strukturieren, Zusammenführen ---------------- */

fn str_object(props: &[(&str, bool)]) -> Value {
    let s = json!({ "type": "string" });
    let arr = json!({ "type": "array", "items": { "type": "string" } });
    let mut p = serde_json::Map::new();
    for (k, is_arr) in props {
        p.insert((*k).into(), if *is_arr { arr.clone() } else { s.clone() });
    }
    json!({ "type": "object", "additionalProperties": false, "required": props.iter().map(|(k, _)| *k).collect::<Vec<_>>(), "properties": p })
}

/// ai.ts STEPS_SCHEMA.
pub fn steps_schema() -> Value {
    str_object(&[("steps", true)])
}

/// ai.ts STRUCTURE_SCHEMA.
pub fn structure_schema() -> Value {
    str_object(&[("title", false), ("core", false), ("bullets", true)])
}

/// ai.ts MERGE_SCHEMA.
pub fn merge_schema() -> Value {
    str_object(&[("title", false), ("body", false), ("bullets", true), ("subtasks", true)])
}

/// ai.ts buildStepsPrompt: 2–6 new subtasks for a task.
pub fn build_steps_prompt(e: &Entry, path: &str) -> String {
    let subs = if e.subtasks.is_empty() { "- (keine)".to_string() } else { e.subtasks.iter().map(|s| format!("- {}", s.text)).collect::<Vec<_>>().join("\n") };
    let style_rules = style_rules();
    format!(
        "Zerlege die folgende Aufgabe in 2–6 konkrete, umsetzbare Unteraufgaben. Nenne nur neue Schritte, die nicht schon als Unteraufgabe existieren.

{style_rules}

Thema: {path}
Aufgabe: {}
{}Vorhandene Unteraufgaben:
{subs}",
        e.title,
        if e.body.is_empty() { String::new() } else { format!("Beschreibung: {}\n", e.body) }
    )
}

/// ai.ts buildStructurePrompt: a long thought as core sentence plus bullets.
pub fn build_structure_prompt(e: &Entry, path: &str) -> String {
    let text = std::iter::once(e.body.as_str()).chain(e.bullets.iter().map(String::as_str)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    let style_rules = style_rules();
    format!(
        "Strukturiere den folgenden Gedanken um: ein Kernsatz plus Stichpunkte.
- Behalte ALLE Fakten, Namen, Zahlen und Entscheidungen. Nichts weglassen, nichts erfinden – nur ordnen.
- title: auf die Kernaussage geschärft (max. ~60 Zeichen).
- core: ein Satz mit der Kernaussage.
- bullets: 2–8 Stichpunkte im Format „Stichwort: Inhalt“ (z. B. „Stand: …“, „Entscheidung: …“, „Offen: …“).
{style_rules}

Thema: {path}
Titel: {}
Text:
\"\"\"
{text}
\"\"\"",
        e.title
    )
}

/// ai.ts buildMergePrompt: the second entry merged into the first.
pub fn build_merge_prompt(target: &Entry, source: &Entry, path: &str) -> String {
    let fmt = |e: &Entry| {
        let mut s = format!("Titel: {}\n", e.title);
        if !e.body.is_empty() {
            s += &format!("Text: {}\n", e.body);
        }
        if !e.bullets.is_empty() {
            s += &format!("Stichpunkte:\n{}\n", e.bullets.iter().map(|b| format!("- {b}")).collect::<Vec<_>>().join("\n"));
        }
        if !e.subtasks.is_empty() {
            s += &format!("Unteraufgaben:\n{}\n", e.subtasks.iter().map(|b| format!("- {}", b.text)).collect::<Vec<_>>().join("\n"));
        }
        s
    };
    let task = target.is_task();
    let style_rules = style_rules();
    format!(
        "Zwei Einträge beschreiben dasselbe. Führe den zweiten in den ersten ({}) zusammen.
- Behalte ALLE Fakten, Namen, Zahlen und Termine aus beiden. Nichts erfinden, Doppeltes nur einmal.
- title: der bessere, prägnante Titel (max. ~60 Zeichen).
- body: {}
- bullets: {}
- subtasks: {}
{style_rules}

Thema: {path}

Eintrag 1 (bleibt bestehen):
{}
Eintrag 2 (wird eingearbeitet):
{}",
        if task { "eine Aufgabe" } else { "einen Gedanken" },
        if task { "1–2 neutrale Sätze." } else { "ein Kernsatz bzw. kurzer Text." },
        if task { "leer." } else { "Stichpunkte im Format „Stichwort: Inhalt“ (leer, wenn nicht nötig)." },
        if task { "alle Unteraufgaben beider Einträge ohne Dopplungen, im Infinitiv." } else { "leer." },
        fmt(target),
        fmt(source)
    )
}

#[cfg(test)]
mod entry_action_tests {
    use super::*;
    use crate::model::{EntryKind, Subtask};

    #[test]
    fn prompts_and_schemas() {
        let e = Entry { kind: EntryKind::Aufgabe, title: "Angebot schicken".into(), body: "Bis Freitag.".into(), subtasks: vec![Subtask { id: "1".into(), text: "PDF".into(), done: false }], ..Default::default() };
        let p = build_steps_prompt(&e, "Kunden › Nordwind");
        assert!(p.contains("Aufgabe: Angebot schicken\nBeschreibung: Bis Freitag.\nVorhandene Unteraufgaben:\n- PDF"), "{p}");
        let g = Entry { title: "Idee".into(), body: "Lang".into(), bullets: vec!["B".into()], ..Default::default() };
        assert!(build_structure_prompt(&g, "X").contains("\"\"\"\nLang\nB\n\"\"\""));
        let m = build_merge_prompt(&e, &g, "X");
        assert!(m.contains("(eine Aufgabe)") && m.contains("Eintrag 2 (wird eingearbeitet):\nTitel: Idee\nText: Lang\nStichpunkte:\n- B"));
        assert_eq!(structure_schema()["required"], json!(["title", "core", "bullets"]));
        assert_eq!(merge_schema()["properties"]["subtasks"]["type"], "array");
        assert_eq!(steps_schema()["additionalProperties"], false);
    }
}
