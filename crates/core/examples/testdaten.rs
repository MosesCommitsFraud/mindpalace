//! Writes a test data set (people, deeply nested topics, tasks due around today) from `testdaten.md` to
//! target/testdaten, separate from the real data: `scripts/testdaten.ps1` creates it and starts the app with it.
//!
//! Lines in testdaten.md: `# Topic {icon}` (more # = deeper, trailing ` ~` = archived), `- thought`, `[ ] task`,
//! `[x] done task`. Entries take `@CODE`, `!priority` (1 to 4), `+days`/`-days`/`0` (due), `| body`, `> step; step`.

use mindpalace_core::model::{AssigneeInfo, Entry, EntryKind, MindpalaceData, Subtask, Topic};
use mindpalace_core::storage;
use std::path::Path;

const PEOPLE: [(&str, &str); 7] = [
    ("AB", "Anna Berger"),
    ("MK", "Mehmet Kaya"),
    ("TR", "Tom Richter"),
    ("LH", "Lena Hoffmann"),
    ("JS", "Julia Stein"),
    ("PW", "Paul Winter"),
    ("SN", "Sofia Neumann"),
];

const DAY: i64 = 86_400_000;

fn entry(line: &str, n: usize, topic: Option<String>, now: i64) -> Entry {
    let (kind, done, rest) = if let Some(r) = line.strip_prefix("[ ] ") {
        (EntryKind::Aufgabe, false, r)
    } else if let Some(r) = line.strip_prefix("[x] ") {
        (EntryKind::Aufgabe, true, r)
    } else {
        (EntryKind::Gedanke, false, line.strip_prefix("- ").unwrap_or_else(|| panic!("unbekannte Zeile: {line}")))
    };
    let (rest, steps) = rest.split_once(" > ").unwrap_or((rest, ""));
    let (rest, body) = rest.split_once(" | ").unwrap_or((rest, ""));
    let created = now - (n as i64 * 7 % 40 + 1) * DAY;
    let mut e = Entry {
        id: format!("test-e{n}"),
        kind,
        body: body.into(),
        topic_id: topic,
        done,
        done_at: done.then_some(now - (n as i64 % 9 + 1) * DAY),
        original: line.into(),
        created_at: created,
        updated_at: created,
        order: n as f64,
        subtasks: steps.split("; ").filter(|s| !s.is_empty()).enumerate().map(|(i, s)| Subtask { id: format!("test-e{n}-s{i}"), text: s.into(), done: i == 0 }).collect(),
        ..Default::default()
    };
    let mut title: Vec<&str> = rest.split(' ').collect();
    // the marks stand at the end of the title
    while let Some(&w) = title.last() {
        let number = w.strip_prefix('!').and_then(|p| p.parse::<u8>().ok());
        if let Some(code) = w.strip_prefix('@') {
            e.assignee = Some(code.into());
        } else if let Some(p) = number {
            e.priority = p;
            e.urgent = p == 4;
        } else if let Some(days) = w.parse::<i64>().ok().filter(|_| w == "0" || w.starts_with(['+', '-'])) {
            e.due = Some((chrono::Local::now().date_naive() + chrono::Duration::days(days)).to_string());
        } else {
            break;
        }
        title.pop();
    }
    e.title = title.join(" ");
    e
}

fn build(text: &str, now: i64) -> MindpalaceData {
    let mut d = MindpalaceData { assignees: PEOPLE.iter().map(|p| p.0.to_string()).collect(), ..Default::default() };
    for (code, name) in PEOPLE {
        let first = name.split(' ').next().unwrap_or_default();
        d.assignee_info.insert(code.into(), AssigneeInfo { name: name.into(), aliases: vec![first.into()] });
    }
    let mut path: Vec<String> = vec![];
    for line in text.lines().map(str::trim_end).filter(|l| !l.is_empty()) {
        let depth = line.chars().take_while(|c| *c == '#').count();
        if depth == 0 {
            d.entries.push(entry(line, d.entries.len(), path.last().cloned(), now));
            continue;
        }
        assert!(depth <= path.len() + 1, "Ebene übersprungen: {line}");
        path.truncate(depth - 1);
        let name = line[depth..].trim();
        let (name, archived) = name.strip_suffix(" ~").map_or((name, false), |n| (n, true));
        let (name, icon) = name.strip_suffix('}').and_then(|n| n.split_once(" {")).map_or((name, None), |(n, i)| (n, Some(i.to_string())));
        let id = format!("test-t{}", d.topics.len());
        d.topics.push(Topic {
            id: id.clone(),
            name: name.into(),
            parent_id: path.last().cloned(),
            archived,
            archived_at: archived.then_some(now),
            icon,
            created_at: now - 60 * DAY,
            ..Default::default()
        });
        path.push(id);
    }
    // two entries without a topic
    for line in ["- Podcast über Wissensmanagement anhören", "[ ] Parkausweis verlängern !2 +3"] {
        d.entries.push(entry(line, d.entries.len(), None, now));
    }
    d
}

fn main() -> anyhow::Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/testdaten");
    std::fs::create_dir_all(&dir)?;
    let dir = std::path::absolute(dir.canonicalize()?.to_string_lossy().trim_start_matches(r"\\?\"))?;
    let data = build(include_str!("testdaten.md"), mindpalace_core::time::now_ms());
    storage::save(&dir.join("daten"), &data)?;
    let settings = serde_json::json!({ "dataDir": dir.join("daten"), "theme": "system", "activeProvider": "claude", "markdownMirror": false });
    std::fs::write(dir.join("settings.json"), serde_json::to_string_pretty(&settings)?)?;
    let _ = std::fs::remove_file(dir.join("ui-native.json"));
    eprintln!("{} Themen, {} Einträge, {} Personen", data.topics.len(), data.entries.len(), data.assignees.len());
    println!("{}", dir.display());
    Ok(())
}
