//! Ported from tests/importParse.test.mjs and tests/import.test.mjs.

use super::mime::*;
use super::*;
use std::io::Write;

fn utf8(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}
fn latin1_bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}
fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
}

#[test]
fn quoted_printable_and_base64() {
    assert_eq!(utf8(&decode_quoted_printable("Gr=C3=BC=C3=9Fe aus K=C3=B6ln=\r\n, bis Freitag =3D sp=C3=A4testens", false)), "Grüße aus Köln, bis Freitag = spätestens");
    assert_eq!(utf8(&decode_quoted_printable("Hallo_Welt", true)), "Hallo Welt");
    assert_eq!(utf8(&decode_base64("SGFsbG8gV2VsdCDDpMO2w7w=")), "Hallo Welt äöü");
    assert_eq!(utf8(&decode_base64("SGFs\r\nbG8")), "Hallo");
    assert_eq!(decode_mime_words("=?utf-8?Q?Angebot_f=C3=BCr?= =?UTF-8?B?TcO8bGxlcg==?="), "Angebot fürMüller");
    assert_eq!(decode_mime_words("Re: =?iso-8859-1?Q?=C4nderung?= Termin"), "Re: Änderung Termin");
}

#[test]
fn html_to_text_keeps_structure() {
    let t = html_to_text(
        "<html><head><style>p{}</style></head><body><p>Hallo&nbsp;Jana,</p><p>bitte bis <b>Freitag</b>:</p><ul><li>Preise &amp; Mengen</li><li>Lieferzeit</li></ul><br>Gr&uuml;&szlig;e</body></html>",
    );
    assert_eq!(t, "Hallo Jana,\n\nbitte bis Freitag:\n\n- Preise & Mengen\n- Lieferzeit\n\nGrüße");
}

#[test]
fn eml_multipart_alternative_quoted_printable() {
    let eml = [
        "From: =?utf-8?Q?J=C3=BCrgen_M=C3=BCller?= <juergen@example.com>",
        "To: ich@example.com",
        "Subject: =?utf-8?B?QW5nZWJvdCBmw7xyIFByb2pla3QgWA==?=",
        "Date: Fri, 04 Dec 2026 14:03:00 +0100",
        "MIME-Version: 1.0",
        "Content-Type: multipart/alternative; boundary=\"b1\"",
        "",
        "Preamble",
        "--b1",
        "Content-Type: text/plain; charset=utf-8",
        "Content-Transfer-Encoding: quoted-printable",
        "",
        "Hallo,",
        "",
        "k=C3=B6nnt ihr das Angebot bis Freitag schicken? Die Preise bitte mit Jana kl=",
        "=C3=A4ren.",
        "",
        "--b1",
        "Content-Type: text/html; charset=utf-8",
        "",
        "<p>HTML-Version</p>",
        "--b1--",
        "Epilog",
    ]
    .join("\r\n");
    let m = parse_eml(eml.as_bytes()).unwrap();
    assert_eq!(m.source, Source::Mail);
    assert_eq!(m.subject, "Angebot für Projekt X");
    assert_eq!(m.from, "Jürgen Müller <juergen@example.com>");
    assert_eq!(m.date.as_deref(), Some("2026-12-04T13:03:00.000Z"));
    assert_eq!(m.body, "Hallo,\n\nkönnt ihr das Angebot bis Freitag schicken? Die Preise bitte mit Jana klären.");
}

#[test]
fn eml_html_only_base64_windows1252_nested_with_attachment() {
    use base64::Engine;
    let html = base64::engine::general_purpose::STANDARD.encode(latin1_bytes("<div>Bitte Rückmeldung zur Lieferung.</div><div>Grüße</div>"));
    let eml = [
        "From: Kunde <k@example.com>",
        "Subject: Lieferung",
        "Content-Type: multipart/mixed; boundary=\"outer\"",
        "",
        "--outer",
        "Content-Type: multipart/alternative; boundary=\"inner\"",
        "",
        "--inner",
        "Content-Type: text/html; charset=windows-1252",
        "Content-Transfer-Encoding: base64",
        "",
        &html,
        "--inner--",
        "--outer",
        "Content-Type: text/plain; name=liste.txt",
        "Content-Disposition: attachment; filename=liste.txt",
        "",
        "nicht der Text",
        "--outer--",
    ]
    .join("\n");
    let m = parse_eml(eml.as_bytes()).unwrap();
    assert_eq!(m.subject, "Lieferung");
    assert_eq!(m.body, "Bitte Rückmeldung zur Lieferung.\nGrüße");
    assert_eq!(m.date, None);
}

/* ---------------- .msg fixture: minimal CFB v3 writer ---------------- */

/// Builds a compound file with the given root streams; small streams go into the mini stream like real .msg files.
fn build_cfb(streams: &[(&str, Vec<u8>)]) -> Vec<u8> {
    const SS: usize = 512;
    const MS: usize = 64;
    const ENDC: u32 = 0xffff_fffe;
    const FREE: u32 = 0xffff_ffff;
    let mut mini_fat: Vec<u32> = vec![];
    let mut mini = vec![];
    let mut placed = vec![];
    for (name, data) in streams {
        let start = mini_fat.len();
        let n = data.len().div_ceil(MS).max(1);
        for i in 0..n {
            mini_fat.push(if i == n - 1 { ENDC } else { (start + i + 1) as u32 });
        }
        let mut padded = vec![0u8; n * MS];
        padded[..data.len()].copy_from_slice(data);
        mini.extend(padded);
        placed.push((name.to_string(), start as u32, data.len() as u32));
    }
    let dir_count = streams.len() + 1;
    let dir_sectors = (dir_count * 128).div_ceil(SS);
    let mini_fat_sectors = (mini_fat.len() * 4).div_ceil(SS);
    let ms_sectors = mini.len().div_ceil(SS);
    let (fat_start, dir_start) = (0usize, 1usize);
    let mini_fat_start = dir_start + dir_sectors;
    let ms_start = mini_fat_start + mini_fat_sectors;
    let mut fat = vec![FREE; 128];
    fat[fat_start] = 0xffff_fffd;
    let mut chain_at = |start: usize, n: usize| {
        for i in 0..n {
            fat[start + i] = if i == n - 1 { ENDC } else { (start + i + 1) as u32 };
        }
    };
    chain_at(dir_start, dir_sectors);
    chain_at(mini_fat_start, mini_fat_sectors);
    chain_at(ms_start, ms_sectors);

    let mut header = vec![0u8; SS];
    header[..8].copy_from_slice(&super::msg::CFB_SIG);
    let w16 = |b: &mut Vec<u8>, o: usize, v: u16| b[o..o + 2].copy_from_slice(&v.to_le_bytes());
    let w32 = |b: &mut Vec<u8>, o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    w16(&mut header, 0x18, 0x3e);
    w16(&mut header, 0x1a, 3);
    w16(&mut header, 0x1c, 0xfffe);
    w16(&mut header, 0x1e, 9);
    w16(&mut header, 0x20, 6);
    w32(&mut header, 0x2c, 1);
    w32(&mut header, 0x30, dir_start as u32);
    w32(&mut header, 0x38, 4096);
    w32(&mut header, 0x3c, mini_fat_start as u32);
    w32(&mut header, 0x40, mini_fat_sectors as u32);
    w32(&mut header, 0x44, ENDC);
    for i in 0..109 {
        w32(&mut header, 0x4c + i * 4, if i == 0 { fat_start as u32 } else { FREE });
    }
    let dir_entry = |name: &str, kind: u8, child: u32, right: u32, start: u32, size: u32| {
        let mut e = vec![0u8; 128];
        let nb = utf16(&format!("{name}\0"));
        e[..nb.len()].copy_from_slice(&nb);
        w16(&mut e, 64, nb.len() as u16);
        e[66] = kind;
        e[67] = 1;
        w32(&mut e, 68, FREE);
        w32(&mut e, 72, right);
        w32(&mut e, 76, child);
        w32(&mut e, 116, start);
        w32(&mut e, 120, size);
        e
    };
    let mut dir = dir_entry("Root Entry", 5, if placed.is_empty() { FREE } else { 1 }, FREE, ms_start as u32, mini.len() as u32);
    for (i, (name, start, size)) in placed.iter().enumerate() {
        let right = if i + 2 <= placed.len() { (i + 2) as u32 } else { FREE };
        dir.extend(dir_entry(name, 2, FREE, right, *start, *size));
    }
    dir.resize(dir_sectors * SS, 0);
    let mut fat_buf = vec![0u8; SS];
    for (i, v) in fat.iter().enumerate() {
        w32(&mut fat_buf, i * 4, *v);
    }
    let mut mini_fat_buf = vec![0xffu8; mini_fat_sectors * SS];
    for (i, v) in mini_fat.iter().enumerate() {
        w32(&mut mini_fat_buf, i * 4, *v);
    }
    let mut ms_buf = vec![0u8; ms_sectors * SS];
    ms_buf[..mini.len()].copy_from_slice(&mini);
    [header, fat_buf, dir, mini_fat_buf, ms_buf].concat()
}

fn props_stream(submit_ms: i64) -> Vec<u8> {
    let mut b = vec![0u8; 48];
    let ft = ((submit_ms + 11_644_473_600_000) as u64) * 10_000;
    b[32..36].copy_from_slice(&((0x0039u32 << 16) | 0x0040).to_le_bytes());
    b[36..40].copy_from_slice(&6u32.to_le_bytes());
    b[40..48].copy_from_slice(&ft.to_le_bytes());
    b
}

#[test]
fn msg_reads_subject_sender_body_and_submit_time() {
    let submit = chrono::NaiveDate::from_ymd_opt(2026, 12, 4).unwrap().and_hms_opt(13, 3, 0).unwrap().and_utc().timestamp_millis();
    let long_body = format!("Hallo zusammen,\r\n\r\nbitte das Angebot für Rothaus bis Freitag prüfen. {}", "Details folgen. ".repeat(10));
    let bytes = build_cfb(&[
        ("__substg1.0_0037001F", utf16("Angebot Rothaus – Rückfrage")),
        ("__substg1.0_0C1A001F", utf16("Jürgen Müller")),
        ("__substg1.0_0C1F001F", utf16("juergen@example.com")),
        ("__substg1.0_1000001F", utf16(&long_body)),
        ("__properties_version1.0", props_stream(submit)),
    ]);
    let m = super::msg::parse_msg(&bytes).unwrap();
    assert_eq!(m.source, Source::Outlook);
    assert_eq!(m.subject, "Angebot Rothaus – Rückfrage");
    assert_eq!(m.from, "Jürgen Müller <juergen@example.com>");
    assert_eq!(m.date.as_deref(), Some("2026-12-04T13:03:00.000Z"));
    assert!(m.body.starts_with("Hallo zusammen,\n\nbitte das Angebot für Rothaus bis Freitag prüfen."));
    assert!(m.body.len() > 150, "multi-mini-sector body read completely");
}

#[test]
fn msg_ansi_subject_and_html_body_fallback() {
    let bytes = build_cfb(&[("__substg1.0_0037001E", latin1_bytes("Änderung Termin\0")), ("__substg1.0_10130102", b"<p>Neuer Termin: <b>Montag</b> 10 Uhr</p>".to_vec())]);
    let m = super::msg::parse_msg(&bytes).unwrap();
    assert_eq!(m.subject, "Änderung Termin");
    assert_eq!(m.body, "Neuer Termin: Montag 10 Uhr");
    assert_eq!(m.date, None);
}

#[test]
fn corrupt_files_fall_back_to_the_file_name() {
    let (err, fb) = parse_import_file("Mail von Jana.msg", b"das ist keine msg").unwrap_err();
    assert_eq!(fb.subject, "Mail von Jana");
    assert!(err.to_lowercase().contains("msg"));
    let truncated = build_cfb(&[("__substg1.0_0037001F", utf16("x"))])[..700].to_vec();
    assert!(parse_import_file("kaputt.msg", &truncated).is_err());
    let ok = parse_import_file("a.eml", b"Subject: Hi\r\n\r\nText").unwrap();
    assert_eq!(ok.file_name.as_deref(), Some("a.eml"));
    assert!(parse_import_file("bild.png", b"x").is_err());
}

#[test]
fn text_import_outlook_teams_url_plain() {
    let o = parse_text_import(
        "Von: Jana Schmidt <jana@example.com>\nGesendet: Freitag, 4. Dezember 2026 14:03\nAn: Team\nBetreff: Preise Q1\n\nBitte die Preisliste bis Montag aktualisieren.",
        None,
    )
    .unwrap();
    assert_eq!(o.source, Source::Outlook);
    assert_eq!(o.from, "Jana Schmidt <jana@example.com>");
    assert_eq!(o.subject, "Preise Q1");
    let local = chrono::DateTime::parse_from_rfc3339(o.date.as_deref().unwrap()).unwrap().with_timezone(&chrono::Local);
    assert_eq!(chrono::Datelike::day(&local), 4);
    assert_eq!(o.body, "Bitte die Preisliste bis Montag aktualisieren.");

    let t = parse_text_import("[10:32] Max Mustermann\nKannst du mir die Folien bis morgen schicken?", None).unwrap();
    assert_eq!((t.source, t.from.as_str(), t.body.as_str()), (Source::Teams, "Max Mustermann", "Kannst du mir die Folien bis morgen schicken?"));
    assert_eq!(parse_text_import("Bitte Review machen", Some("<div itemprop=\"copy-paste-block\">Bitte Review machen</div>")).unwrap().source, Source::Teams);
    assert_eq!(parse_text_import("https://example.com/ticket/42", None).unwrap().source, Source::Web);
    let p = parse_text_import("  Einfach eine Notiz\n\n\n\nmit Absatz ", None).unwrap();
    assert_eq!((p.source, p.body.as_str()), (Source::Text, "Einfach eine Notiz\n\nmit Absatz"));
    assert!(parse_text_import("   ", None).is_none());
    assert_eq!(parse_text_import("", Some("<p>Nur&nbsp;HTML</p>")).unwrap().body, "Nur HTML");
}

#[test]
fn source_line_and_import_prompt() {
    let m = ImportedMessage { source: Source::Outlook, subject: "Preise Q1".into(), from: "Jana Schmidt <jana@example.com>".into(), date: None, body: "Bitte aktualisieren.".into(), file_name: None };
    assert_eq!(source_line(&m), "Outlook, Von Jana Schmidt, Betreff Preise Q1");
    let p = build_import_prompt(&m, &MindpalaceData::default(), None);
    assert!(p.starts_with("Du bist der Assistent einer persönlichen Notiz-App („Mindpalace“). Der Nutzer hat eine Outlook-Mail importiert."));
    assert!(p.contains("Absender: Jana Schmidt <jana@example.com>\nBetreff: Preise Q1"));
    assert!(p.contains("Nachricht:\n\"\"\"\nBetreff: Preise Q1\n\nBitte aktualisieren.\n\"\"\""));
}

/* ---------------- backups ---------------- */

/// Builds a ZIP like the Gedankenbuch artifact's makeZip (method 0) or a deflated one (method 8).
fn make_zip(files: &[(&str, &str)], method: u16) -> Vec<u8> {
    let (mut parts, mut cent) = (vec![], vec![]);
    let mut off = 0u32;
    for (name, content) in files {
        let nb = name.as_bytes();
        let data = if method == 8 {
            let mut e = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
            e.write_all(content.as_bytes()).unwrap();
            e.finish().unwrap()
        } else {
            content.as_bytes().to_vec()
        };
        let mut lh = vec![0u8; 30];
        lh[..4].copy_from_slice(&0x0403_4b50u32.to_le_bytes());
        lh[8..10].copy_from_slice(&method.to_le_bytes());
        lh[18..22].copy_from_slice(&(data.len() as u32).to_le_bytes());
        lh[22..26].copy_from_slice(&(content.len() as u32).to_le_bytes());
        lh[26..28].copy_from_slice(&(nb.len() as u16).to_le_bytes());
        let mut ch = vec![0u8; 46];
        ch[..4].copy_from_slice(&0x0201_4b50u32.to_le_bytes());
        ch[10..12].copy_from_slice(&method.to_le_bytes());
        ch[20..24].copy_from_slice(&(data.len() as u32).to_le_bytes());
        ch[24..28].copy_from_slice(&(content.len() as u32).to_le_bytes());
        ch[28..30].copy_from_slice(&(nb.len() as u16).to_le_bytes());
        ch[42..46].copy_from_slice(&off.to_le_bytes());
        off += (30 + nb.len() + data.len()) as u32;
        parts.extend(lh);
        parts.extend_from_slice(nb);
        parts.extend(data);
        cent.extend(ch);
        cent.extend_from_slice(nb);
    }
    let mut end = vec![0u8; 22];
    end[..4].copy_from_slice(&0x0605_4b50u32.to_le_bytes());
    end[8..10].copy_from_slice(&(files.len() as u16).to_le_bytes());
    end[10..12].copy_from_slice(&(files.len() as u16).to_le_bytes());
    end[12..16].copy_from_slice(&(cent.len() as u32).to_le_bytes());
    end[16..20].copy_from_slice(&off.to_le_bytes());
    [parts, cent, end].concat()
}

fn gb() -> serde_json::Value {
    serde_json::json!({
        "app": "Gedankenbuch", "version": 3,
        "topics": [
            { "id": "t_a", "kind": "topic", "name": "Projekt", "parent": "", "created": 1 },
            { "id": "t_b", "kind": "topic", "name": "Unterpunkt", "parent": "t_a", "created": 2 }
        ],
        "entries": [
            { "id": "e_1", "kind": "entry", "type": "gedanke", "title": "Idee", "text": "Kern der Sache\n- Stichwort: eins\n• zwei", "topic": "t_b", "created": 3 },
            { "id": "e_2", "kind": "entry", "type": "todo", "title": "Anrufen", "text": "", "topic": "t_gone", "assignee": "MF", "prio": true, "subs": [{ "id": "s1", "t": "Nummer suchen", "d": true }], "created": 4 }
        ],
        "archive": [{ "id": "e_3", "kind": "entry", "type": "todo", "title": "Alt", "done": true, "topic": "t_a", "created": 5 }]
    })
}

#[test]
fn reads_gedankenbuch_json_from_stored_and_deflated_zip() {
    let json = gb().to_string();
    for method in [0, 8] {
        let z = make_zip(&[("Projekt.md", "# Projekt\n"), ("gedankenbuch.json", &json)], method);
        let got = zip::backup_json_from_zip(&z).unwrap().unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&got).unwrap(), gb());
    }
}

#[test]
fn prefers_mindpalace_json_in_a_backup_zip() {
    let z = make_zip(&[("a.json", "{}"), ("mindpalace.json", "{\"version\":1}")], 0);
    assert_eq!(zip::backup_json_from_zip(&z).unwrap().as_deref(), Some("{\"version\":1}"));
}

#[test]
fn converts_a_gedankenbuch_export() {
    assert!(gedankenbuch::is_gedankenbuch_backup(&gb()));
    let d = gedankenbuch::from_gedankenbuch(&gb(), &[]);
    assert_eq!(d.topics.len(), 2);
    assert_eq!(d.topics.iter().find(|t| t.id == "t_b").unwrap().parent_id.as_deref(), Some("t_a"));
    let idea = d.entries.iter().find(|e| e.id == "e_1").unwrap();
    assert!(!idea.is_task());
    assert_eq!(idea.body, "Kern der Sache");
    assert_eq!(idea.bullets, vec!["Stichwort: eins", "zwei"]);
    let call = d.entries.iter().find(|e| e.id == "e_2").unwrap();
    assert!(call.is_task() && call.urgent && call.priority == 4);
    assert_eq!(call.topic_id, None, "unknown topic -> Unsortiert");
    assert_eq!(call.subtasks.iter().map(|s| (s.text.as_str(), s.done)).collect::<Vec<_>>(), vec![("Nummer suchen", true)]);
    assert!(d.entries.iter().find(|e| e.id == "e_3").unwrap().archived);
    assert_eq!(d.assignees, vec!["MF"]);
}

#[test]
fn converts_the_artifacts_local_storage_state() {
    let state = serde_json::json!({
        "topics": { "t_a": { "kind": "topic", "name": "Projekt", "parent": "" } },
        "entries": { "e_1": { "kind": "entry", "type": "todo", "title": "X", "topic": "t_a" } },
        "trash": { "e_9": { "kind": "entry", "title": "weg", "deleted": true } },
        "arch": { "e_2": { "kind": "entry", "type": "gedanke", "title": "Y", "archived": true } },
        "cfg": { "cfg_people": { "kind": "config", "people": ["MF", "RS"] } }
    });
    assert!(gedankenbuch::is_gedankenbuch_backup(&state));
    let d = gedankenbuch::from_gedankenbuch(&state, &[]);
    assert_eq!(d.topics.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["t_a"]);
    assert_eq!(d.entries.iter().map(|e| (e.id.as_str(), e.archived)).collect::<Vec<_>>(), vec![("e_1", false), ("e_2", true)]);
    let mut a = d.assignees.clone();
    a.sort();
    assert_eq!(a, vec!["MF", "RS"]);
}

#[test]
fn a_mindpalace_backup_is_not_a_gedankenbuch_one() {
    let mp = serde_json::json!({ "version": 1, "topics": [{ "id": "a", "name": "A", "parentId": null }], "entries": [{ "id": "x", "kind": "aufgabe", "title": "T", "topicId": "a", "subtasks": [] }] });
    assert!(!gedankenbuch::is_gedankenbuch_backup(&mp));
    let b = parse_backup(mp.to_string().as_bytes()).unwrap();
    assert_eq!(b.source, BackupSource::Mindpalace);
    assert_eq!(b.data.entries.len(), 1);
}

#[test]
fn backup_import_merges_by_id() {
    let z = make_zip(&[("gedankenbuch.json", &gb().to_string())], 8);
    let b = parse_backup(&z).unwrap();
    assert_eq!(b.source, BackupSource::Gedankenbuch);
    let mut cur = MindpalaceData { assignees: vec!["MS".into()], ..Default::default() };
    cur.topics.push(crate::model::Topic { id: "t_a".into(), name: "Alt".into(), ..Default::default() });
    merge_backup(&mut cur, &b.data);
    assert_eq!(cur.topics.len(), 2);
    assert_eq!(cur.topics.iter().find(|t| t.id == "t_a").unwrap().name, "Projekt");
    assert_eq!(cur.entries.len(), 3);
    assert_eq!(cur.assignees, vec!["MS", "MF"]);
    assert_eq!(backup_label(&b), "3 Einträge und 2 Themen aus dem Gedankenbuch übernommen");
    assert!(parse_backup(b"{\"topics\":[],\"entries\":[]}").unwrap_err().contains("keine Themen"));
    assert!(parse_backup(b"kein json").is_err());
}
