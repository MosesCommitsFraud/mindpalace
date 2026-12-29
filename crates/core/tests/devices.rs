//! Two PCs and a real gateway on this computer, without a window: each has its own data folder, its own app folder
//! and a thread that owns the palace, as in the app.

use mindpalace_core::devices::keys::Secrets;
use mindpalace_core::devices::{self, CodeKind, Devices, Paired, Status, ToApp, View};
use mindpalace_core::model::{ChatThread, ChatsFile, Entry, MindpalaceData};
use mindpalace_core::resources::{Content, Resource};
use mindpalace_core::undo::History;
use mindpalace_core::{ops, storage};
use mindpalace_gateway::config::Config;
use mindpalace_gateway::server;
use mindpalace_gateway::store::Store;
use mindpalace_link::Reach;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Keys(Mutex<HashMap<String, Vec<u8>>>);

impl Secrets for Keys {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        self.0.lock().unwrap().get(name).cloned()
    }
    fn write(&self, name: &str, value: Option<&[u8]>) -> bool {
        let mut m = self.0.lock().unwrap();
        match value {
            Some(v) => drop(m.insert(name.into(), v.to_vec())),
            None => drop(m.remove(name)),
        }
        true
    }
}

#[derive(Default)]
struct Screen {
    data: MindpalaceData,
    chats: ChatsFile,
    undo: History,
}

/// The app without its window.
struct Pc {
    root: PathBuf,
    folder: PathBuf,
    keys: Arc<Keys>,
    screen: Arc<Mutex<Screen>>,
    devices: Arc<Devices>,
}

impl Pc {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!("mindpalace-pc-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::remove_dir_all(&root).ok();
        let (folder, keys) = (root.join("Daten"), Arc::new(Keys::default()));
        let (screen, devices) = Self::start(&root, &folder, &keys);
        Self { root, folder, keys, screen, devices }
    }

    fn start(root: &Path, folder: &Path, keys: &Arc<Keys>) -> (Arc<Mutex<Screen>>, Arc<Devices>) {
        let (devices, mut rx) = Devices::open(root.join("sync"), keys.clone());
        let screen = Arc::new(Mutex::new(Screen { data: storage::load(folder).unwrap().unwrap_or_default(), chats: storage::load_chats(folder), ..Default::default() }));
        devices.use_folder(folder, &mut screen.lock().unwrap().data);
        let (s, d) = (Arc::downgrade(&screen), Arc::downgrade(&devices));
        let folder = folder.to_path_buf();
        std::thread::spawn(move || {
            while let Some(m) = rx.blocking_recv() {
                let (Some(s), Some(d)) = (s.upgrade(), d.upgrade()) else { return };
                match m {
                    ToApp::News => {}
                    ToApp::Save => {
                        let now = {
                            let s = s.lock().unwrap();
                            d.snapshot(folder.clone(), &s.data, &s.chats, false)
                        };
                        d.save(now).unwrap();
                    }
                    ToApp::Incoming(i) => {
                        let s = &mut *s.lock().unwrap();
                        d.take_in(i, &mut s.data, &mut s.chats, &mut s.undo, false);
                    }
                }
            }
        });
        (screen, devices)
    }

    /// Closes the app and opens it again.
    fn restart(&mut self) {
        self.devices.stop();
        self.save();
        (self.screen, self.devices) = Self::start(&self.root, &self.folder, &self.keys);
    }

    fn screen(&self) -> MutexGuard<'_, Screen> {
        self.screen.lock().unwrap()
    }

    fn save(&self) {
        let now = {
            let s = self.screen();
            self.devices.snapshot(self.folder.clone(), &s.data, &s.chats, false)
        };
        self.devices.save(now).unwrap();
    }

    fn change(&self, f: impl FnOnce(&mut MindpalaceData)) {
        {
            let mut s = self.screen();
            let before = s.data.clone();
            f(&mut s.data);
            s.undo.push("Schritt".into(), before);
        }
        self.save();
    }

    fn write(&self, title: &str) -> String {
        let id = mindpalace_core::model::uid();
        self.change(|d| d.entries.push(Entry { id: id.clone(), title: title.into(), created_at: 1, ..Default::default() }));
        id
    }

    fn edit(&self, id: &str, f: impl FnOnce(&mut Entry)) {
        self.change(|d| f(d.entries.iter_mut().find(|e| e.id == id).unwrap()))
    }

    fn entry(&self, id: &str) -> Entry {
        self.screen().data.entries.iter().find(|e| e.id == id).cloned().unwrap_or_default()
    }

    fn titles(&self) -> Vec<String> {
        let mut t: Vec<String> = self.screen().data.entries.iter().map(|e| e.title.clone()).collect();
        t.sort();
        t
    }

    fn view(&self) -> View {
        self.devices.view()
    }

    async fn pair(&self, code: String, name: &str, recovery: Option<String>) -> Result<Paired, String> {
        let now = {
            let s = self.screen();
            self.devices.snapshot(self.folder.clone(), &s.data, &s.chats, false)
        };
        self.devices.pair(code, name.into(), recovery, now).await
    }

    fn backups(&self) -> usize {
        std::fs::read_dir(self.folder.join(storage::BACKUP_DIR)).map_or(0, |d| d.flatten().filter(|f| f.file_name().to_string_lossy().starts_with("before-pairing")).count())
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        self.devices.stop();
        std::fs::remove_dir_all(&self.root).ok();
    }
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(15), "waited in vain: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

struct Site {
    dir: PathBuf,
    config: Config,
    store: Arc<Store>,
}

impl Site {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("mindpalace-pc-gw-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let store = Arc::new(Store::open(&dir).unwrap());
        Self { config: Config { data: dir.clone(), reach: Reach::Direct, ..Default::default() }, dir, store }
    }
    fn invite(&self) -> String {
        server::invite(&self.store).unwrap().0.to_text()
    }
}

/// Confirms the one device that is waiting at `a`.
async fn accept(a: &Pc) {
    until("the request", || a.view().devices.iter().any(|d| d.waiting)).await;
    let id = a.view().devices.into_iter().find(|d| d.waiting).unwrap().id;
    a.devices.decide_device(id, true).await.unwrap();
}

async fn paired_with(a: &Pc, b: &Pc) {
    let (code, seconds) = a.devices.new_device_code().await.unwrap();
    assert!(seconds > 0 && devices::read_code(&code) == Some(CodeKind::Joins));
    assert_eq!(b.pair(code, "B", None).await.unwrap(), Paired::Waiting);
    accept(a).await;
    until("both in step", || [a, b].iter().all(|p| p.view().status == Status::Current && p.view().pending == 0) && a.titles() == b.titles()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_pcs_and_a_gateway() {
    let g = Site::new("two");
    let (router, _s) = server::start(g.config.clone(), g.store.clone()).await.unwrap();
    let (mut a, mut b) = (Pc::new(), Pc::new());

    a.write("Von A");
    b.write("Von B");
    a.change(|d| drop(ops::create_topic(d, "Arbeit", None)));
    b.change(|d| drop(ops::create_topic(d, "arbeit", None)));
    b.screen().chats.chats.push(ChatThread { id: "c".into(), title: "Frage".into(), updated_at: 5, ..Default::default() });

    let code = g.invite();
    assert!(devices::read_code("MP1-XYZ").is_none() && devices::read_code(&code) == Some(CodeKind::Starts));
    a.pair("MP1-XYZ".into(), "A", None).await.unwrap_err();
    assert_eq!(a.pair(code.clone(), "A", None).await.unwrap(), Paired::First);
    assert_eq!(a.backups(), 2);
    a.pair(g.invite(), "A", None).await.unwrap_err();
    b.pair(code, "B", None).await.unwrap_err();
    assert_eq!((b.view().status, b.devices.recovery_key()), (Status::Off, None));
    until("A in step", || a.view().status == Status::Current).await;

    // both keep their entries
    paired_with(&a, &b).await;
    assert_eq!(a.titles(), ["Von A", "Von B"]);
    assert_eq!(a.screen().chats.chats[0].title, "Frage");
    let (keep, from) = ops::same_topics(&a.screen().data)[0].clone();
    a.change(|d| ops::merge_topics(d, &keep, &from));
    until("one topic left", || b.screen().data.topics.len() == 1).await;

    // a file stays where it is, the others know about it
    let x = b.write("Live");
    until("live on A", || !a.entry(&x).title.is_empty()).await;
    let file = Resource { id: "f".into(), name: "Plan.txt".into(), content: Content::Text("Inhalt".into()) };
    a.edit(&x, |e| e.resources.push(file.clone()));
    until("the file's name on B", || b.entry(&x).resources.first().is_some_and(|r| r.content == Content::Elsewhere { device: "A".into() })).await;

    // undo leaves the other PC's work alone
    a.edit(&x, |e| e.priority = 3);
    until("the priority on B", || b.entry(&x).priority == 3).await;
    b.edit(&x, |e| e.title = "Live 2".into());
    until("the title on A", || a.entry(&x).title == "Live 2").await;
    assert_eq!(a.entry(&x).resources, [file]);
    {
        let s = &mut *a.screen();
        s.undo.undo(&mut s.data).unwrap();
    }
    a.save();
    until("undone on B", || b.entry(&x).priority == 0 && b.entry(&x).title == "Live 2").await;

    // what is typed but not saved yet when something arrives
    a.screen().data.entries.iter_mut().find(|e| e.id == x).unwrap().body = "gerade getippt".into();
    b.write("Dazwischen");
    until("it arrives on A", || a.titles().contains(&"Dazwischen".to_string())).await;
    until("and nothing is lost", || b.entry(&x).body == "gerade getippt").await;
    // a state from before the arrival is saved late
    let late = {
        let s = a.screen();
        a.devices.snapshot(a.folder.clone(), &s.data, &s.chats, false)
    };
    b.write("Danach");
    until("it arrives on A", || a.titles().contains(&"Danach".to_string())).await;
    a.devices.save(late).unwrap();
    a.save();
    until("A has sent everything", || a.view().pending == 0).await;
    assert_eq!((a.titles(), a.titles().len()), (b.titles(), 5));

    // both closed, never open at the same time
    a.devices.stop();
    b.devices.stop();
    a.edit(&x, |e| e.body = "Text A".into());
    tokio::time::sleep(Duration::from_millis(20)).await;
    b.edit(&x, |e| e.body = "Text B".into());
    a.restart();
    until("A in step", || a.view().status == Status::Current && a.view().pending == 0).await;
    a.devices.stop();
    b.restart();
    until("B in step", || b.view().status == Status::Current && b.view().pending == 0).await;
    b.devices.stop();
    a.restart();
    until("the same text", || a.entry(&x).body == b.entry(&x).body && a.view().status == Status::Current).await;
    assert!(a.entry(&x).extra.contains_key("versions"), "the losing text is kept");
    b.restart();

    // unusually much missing: ask before the others lose it too
    for i in 0..40 {
        b.write(&format!("Viel {i}"));
    }
    until("40 more on A", || a.titles().len() == 45).await;
    b.change(|d| d.entries.truncate(3));
    until("the question", || b.view().status == Status::AskAboutLoss { gone: 42, total: 45 }).await;
    assert_eq!(a.titles().len(), 45);
    // something arrives while the question is open
    a.write("Währenddessen");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(b.titles().len(), 3, "nothing comes back before the answer");
    {
        let s = &mut *b.screen();
        b.devices.bring_back(&mut s.data, &mut s.chats, &mut s.undo);
    }
    until("all back on B", || b.titles().len() == 46 && b.view().status == Status::Current).await;
    b.change(|d| d.entries.truncate(3));
    until("the question again", || matches!(b.view().status, Status::AskAboutLoss { .. })).await;
    b.devices.agree_to_loss();
    until("gone everywhere", || a.titles().len() == 3 && b.view().status == Status::Current).await;

    // another data folder comes together with the palace, nothing counts as deleted
    let other = a.root.join("Andere");
    storage::save(&other, &MindpalaceData { entries: vec![Entry { id: "o".into(), title: "Aus dem anderen Ordner".into(), created_at: 1, ..Default::default() }], ..Default::default() }).unwrap();
    a.devices.stop();
    a.folder = other;
    a.restart_from_disk();
    until("both folders together", || a.titles().len() == 4 && b.titles() == a.titles()).await;

    // a folder that could not be read shows an empty screen, which is not the palace
    a.devices.leave_folder();
    a.screen().data = MindpalaceData::default();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(b.titles().len(), 4);
    a.pair(g.invite(), "A", None).await.unwrap_err();
    a.restart_from_disk();
    until("A is back", || a.titles().len() == 4 && a.view().status == Status::Current).await;

    // a new key shuts B out; a new code lets it in again
    a.devices.renew_key().await.unwrap();
    until("B is out", || matches!(b.view().status, Status::Lost(_))).await;
    a.write("Nach dem Schlüsselwechsel");
    b.devices.unpair(false).await.unwrap();
    assert_eq!((b.titles().len(), b.view().status, b.devices.recovery_key()), (4, Status::Off, None));
    paired_with(&a, &b).await;
    assert_eq!(b.titles().len(), 5);

    // all devices lost: the recovery key and a new invitation
    let key = a.devices.recovery_key().unwrap();
    let c = Pc::new();
    c.pair(g.invite(), "C", Some("FALSCH".into())).await.unwrap_err();
    assert_eq!(c.pair(g.invite(), "C", Some(key)).await.unwrap(), Paired::Recovered);
    until("everything on C", || c.titles() == a.titles()).await;

    // while connected: what the sync still reports must not win over the end of the pairing
    for _ in 0..15 {
        let d = Pc::new();
        d.pair(g.invite(), "D", None).await.unwrap();
        until("D is in step", || d.view().status == Status::Current).await;
        d.devices.unpair(false).await.unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(d.view(), View::default());
    }

    a.devices.unpair(true).await.unwrap();
    assert!(g.store.all_devices().unwrap().is_empty());
    router.shutdown().await.ok();
    std::fs::remove_dir_all(&g.dir).ok();
}

impl Pc {
    /// Opens the app without saving first.
    fn restart_from_disk(&mut self) {
        (self.screen, self.devices) = Self::start(&self.root, &self.folder, &self.keys);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn everybody_has_an_area_of_their_own() {
    let g = Site::new("own");
    let (router, _s) = server::start(g.config.clone(), g.store.clone()).await.unwrap();
    let (a, b) = (Pc::new(), Pc::new());
    a.write("Nur für A");
    b.write("Nur für B");
    // one code for two colleagues, and a third who comes too late
    let code = server::team_code(&g.store, "Team", 2, 30).unwrap().0.to_text();
    a.pair(code.clone(), "A", None).await.unwrap();
    b.pair(code.clone(), "B", None).await.unwrap();
    let c = Pc::new();
    assert!(c.pair(code, "C", None).await.is_err() && !c.devices.is_paired());
    until("both in step", || [&a, &b].iter().all(|p| p.view().status == Status::Current && p.view().pending == 0)).await;
    assert_eq!((a.titles(), b.titles()), (vec!["Nur für A".to_string()], vec!["Nur für B".to_string()]));
    assert_ne!(a.devices.recovery_key(), b.devices.recovery_key());
    until("each sees only itself", || (a.view().devices.len(), b.view().devices.len()) == (1, 1)).await;
    a.devices.ai_models().await.unwrap_err();
    router.shutdown().await.ok();
    std::fs::remove_dir_all(&g.dir).ok();
}

async fn fake_ai() -> String {
    use serde_json::{Value, json};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                let mut buf = vec![];
                let mut part = [0; 4096];
                loop {
                    let n = s.read(&mut part).await.unwrap_or(0);
                    buf.extend_from_slice(&part[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                    let len = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length: ").and_then(|v| v.parse().ok())).unwrap_or(0);
                    if n > 0 && body.len() < len {
                        continue;
                    }
                    let answer = if head.starts_with("GET") {
                        json!({ "data": [{ "id": "klein" }] })
                    } else {
                        let b: Value = serde_json::from_str(body).unwrap();
                        let says = if b.get("response_format").is_some() { "Gern!".into() } else { json!({ "title": "Klempner" }).to_string() };
                        json!({ "model": "klein", "choices": [{ "message": { "content": says } }] })
                    }
                    .to_string();
                    s.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", answer.len()).as_bytes()).await.ok();
                    return;
                }
            });
        }
    });
    base
}

/// The way of a colleague with nothing but a code: the AI answers, without an account or an address.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_is_enough_for_the_ai() {
    use mindpalace_core::providers::Task;
    use mindpalace_core::run_ai::run_ai;
    let mut g = Site::new("ai");
    g.config.ai = mindpalace_link::ai::AiServer { base_url: fake_ai().await, ..Default::default() };
    let (router, _s) = server::start(g.config.clone(), g.store.clone()).await.unwrap();
    let mut s = mindpalace_core::settings::Settings::default();
    s.set("/activeProvider", serde_json::json!("gateway"));
    let ask = move || {
        let s = s.clone();
        let schema = serde_json::json!({ "type": "object", "properties": { "title": { "type": "string" } }, "required": ["title"] });
        tokio::task::spawn_blocking(move || run_ai(&s, Task::Chat, "Hallo", &schema))
    };
    // other tests in this file have PCs of their own, so this one is made last and asked right away
    let a = Pc::new();
    a.pair(g.invite(), "A", None).await.unwrap();
    until("in step", || a.view().status == Status::Current).await;
    assert!(!a.devices.ai_models().await.unwrap().is_empty());
    a.devices.make_current();
    let r = ask().await.unwrap().unwrap();
    assert_eq!((r.provider.as_str(), r.data["title"].as_str()), ("gateway", Some("Klempner")));
    a.devices.unpair(false).await.unwrap();
    a.devices.make_current();
    ask().await.unwrap().unwrap_err();
    router.shutdown().await.ok();
    std::fs::remove_dir_all(&g.dir).ok();
}
