//! The whole core as the app uses it: alone, with an AI, and paired over a real gateway on this computer.

use mindpalace_gateway::config::Config;
use mindpalace_gateway::server;
use mindpalace_gateway::store::Store;
use mindpalace_link::ai::{silence, AiServer};
use mindpalace_link::Reach;
use mindpalace_mobile::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct App(Mutex<HashMap<String, Vec<u8>>>, AtomicBool);

const ANSWER: &str = "### Dringend\\n\\n- **Vertrag** [[ID]]\\n  - bis *morgen* [[erfunden]]\\n1. Anrufen [[ID]]\\n\\n| a | b |\\n|---|---|\\n| 1 | `2` |";

impl Observer for App {
    fn changed(&self) {}
    fn sync_changed(&self) {}
}

impl Secrets for App {
    fn read(&self, name: String) -> Option<Vec<u8>> {
        self.0.lock().unwrap().get(&name).cloned()
    }
    fn write(&self, name: String, value: Option<Vec<u8>>) -> bool {
        let mut m = self.0.lock().unwrap();
        match value {
            Some(v) => drop(m.insert(name, v)),
            None => drop(m.remove(&name)),
        }
        true
    }
}

#[async_trait::async_trait]
impl OnDeviceModel for App {
    fn unavailable(&self) -> Option<String> {
        None
    }
    async fn ask(&self, prompt: String, schema: String) -> Result<String, PalaceError> {
        if prompt.contains("Dauert ewig") {
            std::future::pending::<()>().await;
        }
        if let Some((_, id)) = prompt.split_once("Formatiert ") {
            let id = id.split_whitespace().next().unwrap();
            return Ok(format!(r#"{{"answer":"{}","citations":["{id}"]}}"#, ANSWER.replace("ID", id)));
        }
        if self.1.load(Ordering::Relaxed) {
            return Err(PalaceError::Message { text: "kaputt".into() });
        }
        assert!(schema.contains("properties"));
        Ok(if schema.contains("topicPath") {
            r#"{"entries":[{"kind":"aufgabe","title":"Klempner anrufen","body":"Hahn tropft.","bullets":[],"topicPath":"","due":"2030-01-02","urgent":true,"subtasks":["Nummer suchen"],"assignee":"","recurrence":""},
                {"kind":"gedanke","title":"Neuer Hahn","body":"","bullets":[],"topicPath":"Haus › Bad","due":"","urgent":false,"subtasks":[],"assignee":"","recurrence":""}]}"#
        } else {
            r#"{"answer":"Ja.","citations":[]}"#
        }
        .into())
    }
}

struct Phone {
    app: Arc<App>,
    dir: PathBuf,
    core: Arc<Palace>,
}

impl Phone {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("mindpalace-phone-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::remove_dir_all(&dir).ok();
        let app = Arc::new(App(Mutex::default(), AtomicBool::new(false)));
        Self { core: Self::start(&app, &dir), app, dir }
    }
    fn start(app: &Arc<App>, dir: &std::path::Path) -> Arc<Palace> {
        Palace::open(dir.to_str().unwrap().into(), app.clone(), app.clone(), app.clone()).unwrap()
    }
    /// Quits the app and opens it again.
    fn restart(&mut self) {
        self.core.stop_sync();
        self.core.flush();
        self.core = Self::start(&self.app, &self.dir);
    }
    fn write(&self, title: &str) -> String {
        self.core.capture(Capture { title: title.into(), ..Default::default() }).unwrap().unwrap()
    }
    fn entry(&self, id: &str) -> EntryView {
        self.core.state().entries.into_iter().find(|e| e.id == id).unwrap()
    }
    fn titles(&self) -> Vec<String> {
        let mut t: Vec<String> = self.core.state().entries.into_iter().map(|e| e.title).collect();
        t.sort();
        t
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.core.stop_sync();
        self.core.flush();
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(30), "waited in vain: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[test]
fn alone_everything_stays_and_can_be_taken_back() {
    let mut p = Phone::new();
    let topic = p.core.add_topic("Haus".into(), Some("house".into()), None);
    let id = p
        .core
        .capture(Capture {
            title: "Heizung warten".into(),
            body: "Termin vormittags".into(),
            topic_id: Some(topic.clone()),
            priority: Some(4),
            due: Some("2030-05-01".into()),
            repeat: Some(RepeatRule { kind: "monthly".into(), interval: None }),
            assignees: vec!["AB".into()],
            subtasks: vec!["Anrufen".into(), " ".into()],
            remind_at: Some(1_900_000_000_000),
            ..Default::default()
        })
        .unwrap()
        .unwrap();
    p.core.save_person(None, "AB".into(), "Anna".into(), "".into(), true).unwrap_err();
    p.core.save_person(Some("AB".into()), "AB".into(), "Anna".into(), "".into(), true).unwrap();
    p.restart();
    let e = p.entry(&id);
    assert_eq!((e.is_task, e.title.as_str(), e.body.as_str(), e.priority, e.due.as_deref()), (true, "Heizung warten", "Termin vormittags", 4, Some("2030-05-01")));
    assert_eq!((e.subtasks.len(), e.assignees.len(), e.remind_at, e.topic_id.as_deref()), (1, 1, Some(1_900_000_000_000), Some(topic.as_str())));
    let s = p.core.state();
    assert!(s.people[0].me && s.topics[0].open == 1 && s.topics[0].next == [id.clone()]);

    // typing is one step
    let mut before = p.entry(&id);
    for t in ["H", "He", "Hei"] {
        let after = EntryView { title: t.into(), ..before.clone() };
        p.core.update_entry(before, after.clone());
        before = after;
    }
    assert_eq!(p.entry(&id).title, "Hei");
    p.core.undo().unwrap();
    assert_eq!(p.entry(&id).title, "Heizung warten");

    assert!(p.core.toggle_done(id.clone()));
    assert_eq!(p.core.state().entries.len(), 2, "comes back next month");
    p.core.undo();
    assert_eq!(p.core.state().entries.len(), 1);
    p.core.delete_topic(topic.clone());
    assert_eq!(p.entry(&id).topic_id, None);
    p.core.undo();
    assert_eq!(p.entry(&id).topic_id, Some(topic));

    let long = "x".repeat(120);
    let l = p.core.capture(Capture { title: long.clone(), body: "mehr".into(), ..Default::default() }).unwrap().unwrap();
    let l = p.entry(&l);
    assert!(l.title.ends_with('…') && l.body.contains(&long) && l.body.contains("mehr"));
    assert!(p.core.capture(Capture { title: " \n".into(), ..Default::default() }).unwrap().is_none());

    // export, a second phone, and the link
    let q = Phone::new();
    let x = p.core.export().unwrap();
    q.core.import(x.bytes).unwrap();
    assert_eq!(q.titles(), p.titles());
    q.core.import(b"quatsch".to_vec()).unwrap_err();
    assert!(q.core.open_link(p.core.share_link(id).unwrap()).is_some());
    p.core.add_web_link(l.id.clone(), "example.org/a".into(), "".into()).unwrap();
    p.core.add_web_link(l.id, "kein link".into(), "".into()).unwrap_err();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_ai_proposes_and_the_user_decides() {
    let mut p = Phone::new();
    assert!(!p.core.ai_ready());
    p.app.1.store(true, Ordering::Relaxed);
    p.core.set_ai(AiSettings { route: AiRoute::Apple, ..Default::default() }, None, false).unwrap();
    let photo = p.dir.join("foto.jpg");
    std::fs::write(&photo, b"bild").unwrap();
    let files = vec![NewFile { name: "Foto.jpg".into(), path: photo.to_str().unwrap().into() }];
    p.core.capture(Capture { title: "x".into(), files: vec![NewFile { name: "weg".into(), path: "/gibt/es/nicht".into() }], ..Default::default() }).unwrap_err();
    assert!(p.titles().is_empty(), "nothing half stored");
    let c = Capture { files, title: "Klempner dringend, Hahn tropft".into(), due: Some("2031-03-03".into()), use_ai: true, ..Default::default() };
    let id = p.core.capture(c.clone()).unwrap().unwrap();
    until("the failed attempt", || matches!(&p.entry(&id).draft, DraftState::Waiting { reason } if reason == "kaputt")).await;

    // the note survives a restart and is written up as soon as the model works
    p.restart();
    p.app.1.store(false, Ordering::Relaxed);
    p.core.work_on_notes();
    until("the proposal", || matches!(&p.entry(&id).draft, DraftState::Proposed { added } if added.len() == 1)).await;
    let e = p.entry(&id);
    assert_eq!((e.title.as_str(), e.due.as_deref(), e.priority), ("Klempner anrufen", Some("2031-03-03"), 4), "the date set by hand stays");
    assert_eq!(e.resources.len(), 1, "the photo stays with the entry");
    assert_eq!(p.core.state().topics.len(), 2, "the AI may make up topics");
    p.core.update_entry(e.clone(), EntryView { body: "Von Hand".into(), ..e });
    assert!(matches!(&p.entry(&id).draft, DraftState::Proposed { .. }), "editing does not settle it");
    p.core.settle_proposal(id.clone(), false);
    assert!(p.core.state().topics.is_empty(), "nobody needs them any more");
    let e = p.entry(&id);
    assert_eq!((e.title.as_str(), e.draft, p.core.state().entries.len()), ("Klempner dringend, Hahn tropft", DraftState::None, 1));

    let id = p.core.capture(c).unwrap().unwrap();
    until("the second proposal", || matches!(p.entry(&id).draft, DraftState::Proposed { .. })).await;
    p.core.settle_proposal(id.clone(), true);
    assert_eq!(p.core.state().topics.len(), 2, "in use, so they stay");
    assert_eq!((p.entry(&id).draft, p.core.state().entries.len()), (DraftState::None, 3));

    p.core.ask("Alles gut?".into(), false).await.unwrap();
    let s = p.core.state();
    assert_eq!((s.chat.len(), s.chat[1].text.as_str(), s.chat[1].failed), (2, "Ja.", false));

    // Markdown arrives as blocks, invented entries are dropped, real ones are numbered
    p.core.ask(format!("Formatiert {id} bitte"), false).await.unwrap();
    let m = p.core.state().chat.pop().unwrap();
    assert_eq!(m.citations, [id.clone()]);
    assert!(matches!(&m.blocks[0], ChatBlock::Heading { runs } if runs[0].text == "Dringend"));
    let ChatBlock::Item { depth: 0, marker, runs, .. } = &m.blocks[1] else { panic!("{:?}", m.blocks) };
    assert!(marker == "•" && runs[0].bold && runs.iter().filter_map(|r| r.cite).eq([1]), "{runs:?}");
    assert!(matches!(&m.blocks[2], ChatBlock::Item { depth: 1, runs, .. } if runs.iter().all(|r| r.cite.is_none())));
    assert!(m.blocks.iter().any(|b| matches!(b, ChatBlock::Item { marker, .. } if marker == "1.")));
    assert!(matches!(m.blocks.last(), Some(ChatBlock::Table { rows }) if rows.len() == 2 && rows[1][1][0].code));
    let kept = p.core.keep_answer(m.id).unwrap();
    let kept = p.entry(&kept);
    assert!(!kept.is_task && kept.title.starts_with("Formatiert") && kept.body.contains("Klempner anrufen") && !kept.body.contains("[["));

    // an answer that takes too long can be given up, and asked for again
    let core = p.core.clone();
    let asking = tokio::spawn(async move { core.ask("Dauert ewig".into(), false).await });
    until("the question", || p.core.state().answering).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    p.core.stop_answer();
    asking.await.unwrap().unwrap();
    let s = p.core.state();
    assert!(!s.answering && s.chat.last().unwrap().from_user && s.chat.len() == 5);
    let core = p.core.clone();
    let asking = tokio::spawn(async move { core.ask_again(false).await });
    until("the second attempt", || p.core.state().answering).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(p.core.state().chat.len(), 5, "the question stands there once");
    p.core.stop_answer();
    asking.await.unwrap().unwrap();

    // servers outside one's own network only encrypted, and only after agreeing
    let far = AiSettings { route: AiRoute::Server, address: "http://ki.example.com".into(), ..Default::default() };
    p.core.set_ai(far.clone(), None, true).unwrap_err();
    let far = AiSettings { address: "https://ki.example.com".into(), ..far };
    assert!(p.core.needs_consent(far.clone()));
    p.core.set_ai(far.clone(), Some("geheim".into()), false).unwrap();
    assert!(!p.core.ai_ready() && p.core.has_ai_key());
    p.core.set_ai(far, None, true).unwrap();
    assert!(p.core.ai_ready());
    p.core.flush();
    assert!(!std::fs::read_to_string(p.dir.join("phone.json")).unwrap().contains("geheim"));
}

#[tokio::test(flavor = "multi_thread")]
async fn two_phones_and_a_gateway() {
    let dir = std::env::temp_dir().join(format!("mindpalace-phone-gw-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let store = Arc::new(Store::open(&dir).unwrap());
    let config = Config { data: dir.clone(), reach: Reach::Direct, ..Default::default() };
    let (router, _s) = server::start(config.clone(), store.clone()).await.unwrap();
    let invite = || server::invite(&store).unwrap().0.to_text();

    let (mut a, mut b) = (Phone::new(), Phone::new());
    a.write("Von A");
    b.write("Von B");
    a.core.add_topic("Arbeit".into(), None, None);
    b.core.add_topic("arbeit".into(), None, None);
    let code = invite();
    assert!(!a.core.read_code(code.clone()).unwrap().joins && a.core.read_code("MP1-XYZ".into()).is_none());
    assert_eq!(a.core.pair(code.clone(), "Telefon A".into(), None).await.unwrap(), Paired::First);
    b.core.pair(code, "Telefon B".into(), None).await.unwrap_err();
    until("A in step", || a.core.sync_view().status == SyncStatus::Current).await;
    // the operator learns who it is, also when that changes, and only that
    let owner = || store.people().unwrap()[0].called().to_string();
    assert_eq!(owner(), "Telefon A");
    a.core.save_person(None, "AB".into(), String::new(), String::new(), true).unwrap();
    until("the initials at the gateway", || owner() == "AB").await;
    a.core.save_person(Some("AB".into()), "AB".into(), "Anna Berg".into(), String::new(), true).unwrap();
    until("the name at the gateway", || owner() == "Anna Berg").await;
    a.core.save_person(Some("AB".into()), "AB".into(), "Anna Berg".into(), String::new(), false).unwrap();
    until("nobody at the gateway", || owner() == "Telefon A").await;

    // B has to be confirmed on A, both keep their entries
    let code = a.core.new_device_code().await.unwrap();
    assert_eq!(b.core.pair(code.text, "Telefon B".into(), None).await.unwrap(), Paired::Waiting);
    until("the request on A", || a.core.sync_view().devices.iter().any(|d| d.waiting && d.name == "Telefon B")).await;
    assert_eq!(b.titles(), ["Von B"]);
    let id = a.core.sync_view().devices.into_iter().find(|d| d.waiting).unwrap().id;
    a.core.decide_device(id, true).await.unwrap();
    until("everything on both", || a.titles() == ["Von A", "Von B"] && b.titles() == a.titles()).await;
    let same = a.core.same_topics();
    assert_eq!(same.len(), 1);
    a.core.merge_topics(same[0].a.clone(), same[0].b.clone());
    until("one topic left", || b.core.state().topics.len() == 1).await;

    // live, and undo leaves the other phone's work alone
    let x = b.write("Live");
    until("live on A", || a.titles().contains(&"Live".to_string())).await;
    let e = a.entry(&x);
    a.core.update_entry(e.clone(), EntryView { priority: 3, ..e });
    until("the priority on B", || b.entry(&x).priority == 3).await;
    let e = b.entry(&x);
    b.core.update_entry(e.clone(), EntryView { title: "Live 2".into(), ..e });
    until("the title on A", || a.entry(&x).title == "Live 2").await;
    a.core.undo();
    until("undone on B", || b.entry(&x).priority == 0 && b.entry(&x).title == "Live 2").await;

    // both offline, both restarted, both write
    a.core.stop_sync();
    b.core.stop_sync();
    a.write("Offline A");
    b.write("Offline B");
    let (ea, eb) = (a.entry(&x), b.entry(&x));
    a.core.update_entry(ea.clone(), EntryView { body: "Text A".into(), ..ea });
    tokio::time::sleep(Duration::from_millis(20)).await;
    b.core.flush();
    b.core.update_entry(eb.clone(), EntryView { body: "Text B".into(), ..eb });
    a.restart();
    b.restart();
    assert!(a.core.sync_once().await && b.core.sync_once().await && a.core.sync_once().await);
    assert_eq!(a.titles(), b.titles());
    assert_eq!(a.titles().len(), 5);
    let (ea, eb) = (a.entry(&x), b.entry(&x));
    assert_eq!(ea.body, eb.body);
    assert_eq!(ea.versions.len() + eb.versions.len(), 2, "the losing text is kept");
    a.core.settle_version(x.clone(), ea.versions[0].id.clone(), true);
    assert_eq!((a.entry(&x).body, a.entry(&x).versions.len()), (ea.versions[0].text.clone(), 0));

    // the gateway goes away and comes back
    a.core.start_sync();
    b.core.start_sync();
    until("both back", || [&a, &b].iter().all(|p| p.core.sync_view().status == SyncStatus::Current)).await;
    router.shutdown().await.ok();
    until("A notices", || matches!(a.core.sync_view().status, SyncStatus::Offline { .. })).await;
    a.write("Ohne Gateway");
    // the address stays the same in reality; here the port changes, so the phones are told
    let (router, _s) = server::start(config, store.clone()).await.unwrap();
    let addr = mindpalace_link::Gateway::from_addr(&router.endpoint().addr(), Reach::Direct);
    for p in [&mut a, &mut b] {
        p.core.stop_sync();
        p.core.flush();
        let f = p.dir.join("phone.json");
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        v["pairing"]["gateway"] = serde_json::to_value(&addr).unwrap();
        std::fs::write(&f, v.to_string()).unwrap();
        p.core = Phone::start(&p.app, &p.dir);
        p.core.start_sync();
    }
    until("the note written meanwhile", || b.titles().contains(&"Ohne Gateway".to_string())).await;

    // unusually much missing after a start, as with an old backup: ask before the others lose it too
    for i in 0..40 {
        b.write(&format!("Viel {i}"));
    }
    until("40 more on A", || a.titles().len() == 46).await;
    b.core.stop_sync();
    b.core.flush();
    let f = b.dir.join("mindpalace.json");
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    v["entries"].as_array_mut().unwrap().truncate(2);
    std::fs::write(&f, v.to_string()).unwrap();
    b.core = Phone::start(&b.app, &b.dir);
    b.core.start_sync();
    until("the question", || matches!(b.core.sync_view().status, SyncStatus::AskAboutLoss { gone: 44, .. })).await;
    assert_eq!(a.titles().len(), 46);
    b.core.answer_loss(false);
    until("all back on B", || b.titles().len() == 46 && b.core.sync_view().status == SyncStatus::Current).await;

    // a new key shuts B out; a new code lets it in again
    a.core.renew_key().await.unwrap();
    until("B is out", || matches!(b.core.sync_view().status, SyncStatus::Lost { .. })).await;
    a.write("Danach");
    b.core.unpair(false).await.unwrap();
    assert_eq!(b.titles().len(), 46, "the data stays");
    let code = a.core.new_device_code().await.unwrap();
    b.core.pair(code.text, "B".into(), None).await.unwrap();
    until("B asks again", || a.core.sync_view().devices.iter().any(|d| d.waiting)).await;
    let id = a.core.sync_view().devices.into_iter().find(|d| d.waiting).unwrap().id;
    a.core.decide_device(id, true).await.unwrap();
    until("B has the new entry", || b.titles().contains(&"Danach".to_string())).await;

    // all phones lost: the recovery key and a new invitation
    let key = a.core.recovery_key().unwrap();
    let c = Phone::new();
    c.core.pair(invite(), "C".into(), Some("FALSCH".into())).await.unwrap_err();
    assert_eq!(c.core.pair(invite(), "C".into(), Some(key)).await.unwrap(), Paired::Recovered);
    until("everything on C", || c.titles() == a.titles()).await;

    // while connected: what the sync still reports must not win over the end of the pairing
    for _ in 0..30 {
        let d = Phone::new();
        d.core.pair(invite(), "D".into(), None).await.unwrap();
        until("D is in step", || d.core.sync_view().status == SyncStatus::Current).await;
        d.core.unpair(false).await.unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(d.core.sync_view().status, SyncStatus::Off);
    }

    a.core.unpair(true).await.unwrap();
    assert!(store.all_devices().unwrap().is_empty());
    router.shutdown().await.ok();
    std::fs::remove_dir_all(&dir).ok();
}

/// A speech model that understands the same sentence every time.
async fn fake_ears() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let (mut buf, mut part) = (vec![], [0; 4096]);
            // the form ends with its closing boundary
            while !buf.ends_with(b"--\r\n") {
                match s.read(&mut part).await {
                    Ok(n) if n > 0 => buf.extend_from_slice(&part[..n]),
                    _ => break,
                }
            }
            let answer = r#"{"text":" Milch kaufen. "}"#;
            s.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", answer.len()).as_bytes()).await.ok();
        }
    });
    base
}

#[tokio::test(flavor = "multi_thread")]
async fn speech_becomes_text_over_the_gateway() {
    let dir = std::env::temp_dir().join(format!("mindpalace-phone-speech-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let store = Arc::new(Store::open(&dir).unwrap());
    let dictation = AiServer { base_url: fake_ears().await, model: "ohr".into(), ..Default::default() };
    let config = Config { data: dir.clone(), reach: Reach::Direct, dictation, ..Default::default() };
    let (router, _s) = server::start(config, store.clone()).await.unwrap();

    let mut a = Phone::new();
    assert!(!a.core.dictation_ready());
    a.core.transcribe(silence(), None).await.unwrap_err();
    a.core.pair(server::invite(&store).unwrap().0.to_text(), "A".into(), None).await.unwrap();
    until("the speech model is known", || a.core.dictation_ready()).await;
    assert_eq!(a.core.transcribe(silence(), Some("de".into())).await.unwrap(), "Milch kaufen.");
    a.core.transcribe(b"kein Ton".to_vec(), None).await.unwrap_err();

    // the button is there right after a start, before the gateway has answered
    a.restart();
    assert!(a.core.dictation_ready());
    a.core.unpair(false).await.unwrap();
    assert!(!a.core.dictation_ready());
    router.shutdown().await.ok();
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn files_travel_and_can_be_fetched_again() {
    let dir = std::env::temp_dir().join(format!("mindpalace-phone-files-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let store = Arc::new(Store::open(&dir.join("gw")).unwrap());
    let config = Config { data: dir.join("gw"), reach: Reach::Direct, storage_limit: 4 * 1024 * 1024, ..Default::default() };
    let (router, _s) = server::start(config, store.clone()).await.unwrap();
    let source = dir.join("bild.bin");
    let bytes: Vec<u8> = (0..1_500_000u32).map(|i| (i % 253) as u8).collect();
    std::fs::write(&source, &bytes).unwrap();
    let source = source.to_str().unwrap().to_string();

    // alone: stays through a restart, undo and a backup
    let mut a = Phone::new();
    let id = a.write("Mit Bild");
    a.core.add_file(id.clone(), "Plan.png".into(), source.clone()).unwrap();
    a.core.add_file(id.clone(), "x".into(), dir.to_str().unwrap().into()).unwrap_err();
    let r = a.entry(&id).resources[0].clone();
    assert_eq!((r.name.as_str(), r.size, r.here), ("Plan.png", Some(1_500_000), true));
    a.core.remove_resource(id.clone(), r.id.clone());
    a.core.undo().unwrap();
    a.restart();
    let p = a.core.open_file(r.id.clone()).await.unwrap();
    assert!(p.ends_with("Plan.png") && std::fs::read(&p).unwrap() == bytes);
    let x = a.core.export().unwrap();
    assert_eq!(x.left_out, 0);
    let c = Phone::new();
    c.core.import(x.bytes.clone()).unwrap();
    let n = NewFile { name: "Beleg".into(), path: source.clone() };
    let with = c.core.capture(Capture { title: "Beleg".into(), files: vec![n], ..Default::default() }).unwrap().unwrap();
    assert_eq!(c.entry(&with).resources.len(), 1);
    c.core.undo();
    assert_eq!(c.titles(), ["Mit Bild"], "text and file are one step");
    let copy = c.entry(&id).resources[0].clone();
    assert!(std::fs::read(c.core.open_file(copy.id).await.unwrap()).unwrap() == bytes);
    // importing its own backup neither doubles nor loses the file
    a.core.import(x.bytes).unwrap();
    assert_eq!((a.entry(&id).resources.len(), a.core.storage_view().files), (1, 1_500_000));
    let json = std::fs::read(a.dir.join("mindpalace.json")).unwrap();
    assert!(json.len() < 100_000, "contents are not in the data");

    // two phones: B sees it at once and gets it when it is opened
    a.core.pair(server::team_code(&store, "", 3, 1).unwrap().0.to_text(), "A".into(), None).await.unwrap();
    until("the upload", || a.core.storage_view().list.iter().all(|f| f.on_server)).await;
    // the size is asked for after the last piece, so it follows a moment later
    until("its size", || a.core.storage_view().server.is_some_and(|s| s.files > 1_500_000)).await;
    let s = a.core.storage_view().server.unwrap();
    assert!(s.files > 1_500_000 && s.files < 1_501_000 && s.entries > 0 && s.limit == 4 * 1024 * 1024);
    let b = Phone::new();
    b.core.pair(a.core.new_device_code().await.unwrap().text, "B".into(), None).await.unwrap();
    until("the request", || a.core.sync_view().devices.iter().any(|d| d.waiting)).await;
    let device = a.core.sync_view().devices.into_iter().find(|d| d.waiting).unwrap().id;
    a.core.decide_device(device, true).await.unwrap();
    until("the entry on B", || b.titles() == ["Mit Bild"]).await;
    let r = b.entry(&id).resources[0].clone();
    assert!(!r.here && r.size == Some(1_500_000));
    assert!(std::fs::read(b.core.open_file(r.id.clone()).await.unwrap()).unwrap() == bytes);
    assert!(b.entry(&id).resources[0].here);
    for f in std::fs::read_dir(dir.join("gw")).unwrap() {
        let raw = std::fs::read(f.unwrap().path()).unwrap();
        assert!(!raw.windows(40).any(|w| w == &bytes[..40]), "readable at the gateway");
    }

    // room on the phone, and back again
    assert_eq!(a.core.free_space().await.unwrap(), 1_500_000);
    assert!(!a.entry(&id).resources[0].here && a.core.storage_view().files == 0);

    // too much for the gateway: said clearly, the file stays here
    std::fs::write(dir.join("gross.bin"), vec![7u8; 3_000_000]).unwrap();
    a.core.add_file(id.clone(), "Groß.bin".into(), dir.join("gross.bin").to_str().unwrap().into()).unwrap();
    until("the limit", || a.core.sync_view().files_problem.is_some_and(|p| p.contains("4 MB"))).await;
    let big = a.entry(&id).resources[1].clone();
    a.core.remove_resource(id.clone(), big.id);
    until("the problem is gone", || a.core.sync_view().files_problem.is_none()).await;

    // a new key: what lay only at the gateway is not lost
    b.core.free_space().await.unwrap();
    a.core.renew_key().await.unwrap();
    assert!(a.entry(&id).resources[0].here);
    until("sent again with the new key", || a.core.storage_view().list.iter().all(|f| f.on_server)).await;
    a.core.free_space().await.unwrap();
    a.core.unpair(true).await.unwrap();
    assert!(std::fs::read(a.core.open_file(r.id).await.unwrap()).unwrap() == bytes);
    router.shutdown().await.ok();
    std::fs::remove_dir_all(&dir).ok();
}

/// The operator deletes a file while a phone still has it: it must neither come back nor take the phone's copy along.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_deleted_by_the_operator_stays_deleted() {
    let dir = std::env::temp_dir().join(format!("mindpalace-phone-deleted-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let store = Arc::new(Store::open(&dir.join("gw")).unwrap());
    let config = Config { data: dir.join("gw"), reach: Reach::Direct, storage_limit: 4 * 1024 * 1024, ..Default::default() };
    let (router, _s) = server::start(config, store.clone()).await.unwrap();
    let file = |name: &str, size: usize| {
        std::fs::write(dir.join(name), vec![7u8; size]).unwrap();
        dir.join(name).to_str().unwrap().to_string()
    };
    let mut a = Phone::new();
    let id = a.write("Mit Datei");
    a.core.add_file(id.clone(), "a.pdf".into(), file("a.pdf", 2_000_000)).unwrap();
    a.core.pair(server::team_code(&store, "", 1, 0).unwrap().0.to_text(), "A".into(), None).await.unwrap();
    until("the upload", || a.core.storage_view().list.iter().all(|f| f.on_server)).await;

    let person = store.people().unwrap()[0].id.clone();
    let stored = store.files_of(Some(&person)).unwrap();
    assert_eq!(stored[0].kind, "pdf", "the operator sees what it is");
    // as if it had been sent by an app that did not say it
    store.describe_files(&store.all_devices().unwrap()[0].id, &[(stored[0].id.clone(), String::new())]).unwrap();
    assert_eq!(store.files_of(Some(&person)).unwrap()[0].kind, "");
    a.restart();
    a.core.start_sync();
    until("the kind of the old file", || store.files_of(Some(&person)).unwrap()[0].kind == "pdf").await;
    assert!(!a.core.storage_view().list[0].removed);
    assert!(store.delete_files(&person, &[stored[0].id.clone()]).unwrap() > 2_000_000);
    a.restart();
    a.core.start_sync();
    // a second file shows that the exchange has run; both together would not fit if the first were counted
    a.core.add_file(id.clone(), "b.pdf".into(), file("b.pdf", 3_000_000)).unwrap();
    until("the second file", || a.core.storage_view().list.iter().any(|f| f.name == "b.pdf" && f.on_server)).await;
    let l = store.files_of(Some(&person)).unwrap();
    assert_eq!(l.iter().map(|f| f.state).collect::<Vec<_>>(), ["complete", "removed"]);
    let gone = |a: &Phone| a.core.storage_view().list.into_iter().find(|f| f.name == "a.pdf").unwrap();
    assert!(gone(&a).here && !gone(&a).on_server && gone(&a).removed);
    // on a phone without the file it says why it does not open
    let b = Phone::new();
    b.core.pair(a.core.new_device_code().await.unwrap().text, "B".into(), None).await.unwrap();
    until("the request", || a.core.sync_view().devices.iter().any(|d| d.waiting)).await;
    let device = a.core.sync_view().devices.into_iter().find(|d| d.waiting).unwrap().id;
    a.core.decide_device(device, true).await.unwrap();
    until("B knows it", || b.core.storage_view().list.iter().any(|f| f.name == "a.pdf" && f.removed && !f.here)).await;
    let e = b.core.open_file(gone(&b).resource).await.unwrap_err().to_string();
    assert!(e.contains("auf dem Server gelöscht"), "{e}");
    drop(b);
    assert_eq!(a.core.free_space().await.unwrap(), 3_000_000, "the only copy stays on the phone");
    assert!(gone(&a).here);

    // nor does a new key bring it back
    a.core.renew_key().await.unwrap();
    until("the second file again", || a.core.storage_view().list.iter().any(|f| f.name == "b.pdf" && f.on_server)).await;
    let person = store.people().unwrap()[0].id.clone();
    assert_eq!(store.files_of(Some(&person)).unwrap().iter().filter(|f| f.state == "removed").count(), 1);

    // allowed again, it comes back by itself; for both files the person needs more room
    store.set_person(&person, None, Some(Some(10))).unwrap();
    store.allow_files(&person, &[stored[0].id.clone()]).unwrap();
    a.restart();
    a.core.start_sync();
    until("the upload after it is allowed", || gone(&a).on_server && !gone(&a).removed).await;
    router.shutdown().await.ok();
    std::fs::remove_dir_all(&dir).ok();
}

/// Leaving old chats out when saving would look like deleting them, and that travels to every device.
#[tokio::test(flavor = "multi_thread")]
async fn many_chats_survive_a_restart() {
    let mut p = Phone::new();
    p.core.set_ai(AiSettings { route: AiRoute::Apple, ..Default::default() }, None, true).unwrap();
    for n in 0..60 {
        p.core.open_chat(None);
        p.core.ask(format!("Frage {n}"), false).await.unwrap();
    }
    assert_eq!(p.core.state().chats.len(), 60);
    p.restart();
    assert_eq!(p.core.state().chats.len(), 60);
}
