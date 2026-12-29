//! The whole core as the app uses it: alone, with an AI, and paired over a real gateway on this computer.

use mindpalace_gateway::config::Config;
use mindpalace_gateway::server;
use mindpalace_gateway::store::Store;
use mindpalace_link::Reach;
use mindpalace_mobile::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct App(Mutex<HashMap<String, Vec<u8>>>, AtomicBool);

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
    async fn ask(&self, _prompt: String, schema: String) -> Result<String, PalaceError> {
        if self.1.load(Ordering::Relaxed) {
            return Err(PalaceError::Message { text: "kaputt".into() });
        }
        assert!(schema.contains("properties"));
        Ok(if schema.contains("topicPath") {
            r#"{"entries":[{"kind":"aufgabe","title":"Klempner anrufen","body":"Hahn tropft.","bullets":[],"topicPath":"","due":"2030-01-02","urgent":true,"subtasks":["Nummer suchen"],"assignee":"","recurrence":""},
                {"kind":"gedanke","title":"Neuer Hahn","body":"","bullets":[],"topicPath":"","due":"","urgent":false,"subtasks":[],"assignee":"","recurrence":""}]}"#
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
        self.core.capture(Capture { title: title.into(), ..Default::default() }).unwrap()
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
        assert!(t.elapsed() < Duration::from_secs(15), "waited in vain: {what}");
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
    let l = p.core.capture(Capture { title: long.clone(), body: "mehr".into(), ..Default::default() }).unwrap();
    let l = p.entry(&l);
    assert!(l.title.ends_with('…') && l.body.contains(&long) && l.body.contains("mehr"));
    assert!(p.core.capture(Capture { title: " \n".into(), ..Default::default() }).is_none());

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
    let c = Capture { title: "Klempner dringend, Hahn tropft".into(), due: Some("2031-03-03".into()), use_ai: true, ..Default::default() };
    let id = p.core.capture(c.clone()).unwrap();
    until("the failed attempt", || matches!(&p.entry(&id).draft, DraftState::Waiting { reason } if reason == "kaputt")).await;

    // the note survives a restart and is written up as soon as the model works
    p.restart();
    p.app.1.store(false, Ordering::Relaxed);
    p.core.work_on_notes();
    until("the proposal", || p.entry(&id).draft == DraftState::Proposed { more: 1 }).await;
    let e = p.entry(&id);
    assert_eq!((e.title.as_str(), e.due.as_deref(), e.priority), ("Klempner anrufen", Some("2031-03-03"), 4), "the date set by hand stays");
    p.core.settle_proposal(id.clone(), false);
    let e = p.entry(&id);
    assert_eq!((e.title.as_str(), e.draft, p.core.state().entries.len()), ("Klempner dringend, Hahn tropft", DraftState::None, 1));

    let id = p.core.capture(c).unwrap();
    until("the second proposal", || matches!(p.entry(&id).draft, DraftState::Proposed { .. })).await;
    p.core.settle_proposal(id.clone(), true);
    assert_eq!((p.entry(&id).draft, p.core.state().entries.len()), (DraftState::None, 3));

    p.core.ask("Alles gut?".into(), false).await.unwrap();
    let s = p.core.state();
    assert_eq!((s.chat.len(), s.chat[1].text.as_str(), s.chat[1].failed), (2, "Ja.", false));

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

    // unusually much missing: ask before the others lose it too
    for i in 0..40 {
        b.write(&format!("Viel {i}"));
    }
    until("40 more on A", || a.titles().len() == 46).await;
    let ids: Vec<String> = b.core.state().entries.into_iter().map(|e| e.id).collect();
    b.core.stop_sync();
    for id in ids.iter().take(44) {
        b.core.delete_entry(id.clone());
    }
    b.core.empty_trash();
    b.core.flush();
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
