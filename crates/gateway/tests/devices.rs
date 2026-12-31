//! Real connections on this computer: pairing, syncing without ever being online together, removal, recovery, AI.

use mindpalace_gateway::config::Config;
use mindpalace_gateway::server;
use mindpalace_gateway::store::Store;
use mindpalace_link::ai::{AiServer, silence};
use mindpalace_link::proto::{ErrorCode, Event, MAX_AUDIO, PIECE};
use mindpalace_link::sync::{Side, round};
use mindpalace_link::ticket::palace_id;
use mindpalace_link::{Link, Reach, Ticket, net};
use mindpalace_palace::model::{ChatsFile, Entry, MindpalaceData};
use mindpalace_sync::{Change, PalaceKey, Replica};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Phone {
    secret: [u8; 32],
    state: Mutex<(MindpalaceData, Replica)>,
}

impl Phone {
    fn new(name: &str) -> Self {
        Self { secret: net::new_secret(), state: Mutex::new((Default::default(), Replica::new(name))) }
    }
    fn write(&self, title: &str) {
        let mut s = self.state.lock().unwrap();
        let (d, r) = &mut *s;
        d.entries.push(Entry { id: format!("{}-{title}", r.device), title: title.into(), ..Default::default() });
        r.observe(d, &ChatsFile::default(), "Test", 1_000_000);
    }
    fn titles(&self) -> Vec<String> {
        let mut t: Vec<String> = self.state.lock().unwrap().0.entries.iter().map(|e| e.title.clone()).collect();
        t.sort();
        t
    }
}

impl Side for Phone {
    fn cursor(&self) -> u64 {
        self.state.lock().unwrap().1.cursor
    }
    fn outbox(&self, max: usize) -> Vec<Change> {
        self.state.lock().unwrap().1.outbox.iter().take(max).cloned().collect()
    }
    fn confirm(&self, n: usize) {
        self.state.lock().unwrap().1.confirm(n);
    }
    fn receive(&self, c: Vec<Change>, cursor: u64) {
        let mut s = self.state.lock().unwrap();
        let (d, r) = &mut *s;
        r.apply(c, 1_000_000);
        r.cursor = cursor;
        *d = r.data(d, &ChatsFile::default()).0;
    }
    fn everything(&self) -> Vec<Change> {
        self.state.lock().unwrap().1.snapshot()
    }
    fn owner(&self) -> String {
        self.state.lock().unwrap().1.owner()
    }
    fn start_over(&self) {
        let mut s = self.state.lock().unwrap();
        s.1.outbox = s.1.snapshot();
        s.1.cursor = 0;
    }
}

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("mindpalace-gateway-test-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        Self(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// An AI server that accepts json_schema without a word and then ignores it.
async fn fake_ai() -> String {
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
                    let speech = head.starts_with("POST ") && head.contains("/v1/audio/transcriptions ");
                    let deaf = speech && body.contains("name=\"model\"\r\n\r\ntext\r\n");
                    let answer = if deaf {
                        json!({ "error": { "message": "The model does not support Transcriptions API" } })
                    } else if speech {
                        assert!(body.contains("name=\"model\"\r\n\r\nklein\r\n") && body.contains("RIFF"));
                        json!({ "text": format!(" Diktiert, {} ", if body.contains("name=\"language\"\r\n\r\nde\r\n") { "deutsch" } else { "?" }) })
                    } else if head.starts_with("GET") {
                        // the second address also has a model that cannot listen
                        if head.starts_with("GET /two/") { json!({ "data": [{ "id": "text" }, { "id": "klein" }] }) } else { json!({ "data": [{ "id": "klein" }] }) }
                    } else {
                        let b: Value = serde_json::from_str(body).unwrap();
                        let says = if b.get("response_format").is_some() { "Gern!".into() } else { json!({ "title": "Klempner" }).to_string() };
                        json!({ "model": "klein", "choices": [{ "message": { "content": says } }] })
                    }
                    .to_string();
                    s.write_all(format!("HTTP/1.1 {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", if deaf { "400 Bad Request" } else { "200 OK" }, answer.len()).as_bytes()).await.ok();
                    return;
                }
            });
        }
    });
    base
}

fn config(dir: &Dir, ai: &str) -> Config {
    Config { data: dir.0.clone(), ai: AiServer { base_url: ai.into(), ..Default::default() }, dictation: AiServer { base_url: ai.into(), ..Default::default() }, reach: Reach::Direct, relay: None, admin_tools: true, storage_limit: 5 * 1024 * 1024 }
}

/// Without a relay nothing tells the devices a new address: they only know the one from their invitation.
#[tokio::test(flavor = "multi_thread")]
async fn found_again_after_a_restart_without_a_relay() {
    let dir = Dir::new("restart");
    let start = async || server::start(config(&dir, ""), Arc::new(Store::open(&dir.0).unwrap())).await.unwrap();
    let ports = |r: &iroh::protocol::Router| {
        let mut p: Vec<u16> = r.endpoint().bound_sockets().iter().map(|a| a.port()).collect();
        p.dedup();
        p
    };
    // a program that has ended gives its port back at once, a router in the same program a moment later
    let stop = async |r: iroh::protocol::Router, port: u16| {
        r.shutdown().await.ok();
        drop(r);
        for _ in 0..50 {
            if std::net::UdpSocket::bind(("0.0.0.0", port)).is_ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("port {port} is still taken");
    };
    let (router, s) = start().await;
    let first = ports(&router);
    assert_eq!(first.len(), 1, "the same for IPv4 and IPv6");
    let t = server::invite(&Store::open(&dir.0).unwrap()).unwrap().0;
    let (a, key) = (Phone::new("a"), PalaceKey::generate());
    let la = Link::new(&a.secret, t.gateway.clone()).await.unwrap();
    la.redeem(&t.code, &palace_id(&key), "Telefon").await.unwrap();
    a.write("Vorher");
    round(&la, &key, &a).await.unwrap();
    la.close().await;
    drop(s);
    stop(router, first[0]).await;

    // versions up to 0.6.0 left only the address of their last run
    Store::open(&dir.0).unwrap().set_meta("port", "").unwrap();
    let (router, s) = start().await;
    a.write("Nachher");
    let la = Link::new(&a.secret, t.gateway.clone()).await.unwrap();
    round(&la, &key, &a).await.expect("the device finds the restarted gateway");
    la.close().await;
    drop(s);
    stop(router, first[0]).await;

    // somebody else has the port: the gateway runs all the same, and takes the port back when it is free
    let other = std::net::UdpSocket::bind(("0.0.0.0", first[0])).unwrap();
    let (router, s) = start().await;
    assert_ne!(ports(&router), first);
    router.shutdown().await.ok();
    drop((router, s, other));
    let (router, _s) = start().await;
    assert_eq!(ports(&router), first);
    let la = Link::new(&a.secret, t.gateway.clone()).await.unwrap();
    round(&la, &key, &a).await.unwrap();
    la.close().await;
    router.shutdown().await.ok();
}

/// Anybody can connect. That must not cost those who are paired their gateway.
#[tokio::test(flavor = "multi_thread")]
async fn strangers_do_not_crowd_out_devices() {
    let dir = Dir::new("strangers");
    let store = Arc::new(Store::open(&dir.0).unwrap());
    let (router, _s) = server::start(config(&dir, ""), store.clone()).await.unwrap();
    let t = server::invite(&store).unwrap().0;
    let (a, key) = (Phone::new("a"), PalaceKey::generate());
    let la = Link::new(&a.secret, t.gateway.clone()).await.unwrap();
    la.redeem(&t.code, &palace_id(&key), "Telefon").await.unwrap();
    // from its first request on it is no stranger any more
    round(&la, &key, &a).await.unwrap();

    let stranger = net::bind(&net::new_secret(), Reach::Direct, None, vec![]).await.unwrap();
    let addr = t.gateway.addr().unwrap();
    let mut open = vec![];
    for _ in 0..70 {
        open.push(stranger.connect(addr.clone(), mindpalace_link::proto::ALPN).await.unwrap());
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let refused = open.iter().filter(|c| c.close_reason().is_some()).count();
    assert_eq!(refused, 6, "64 places for strangers");

    // the paired device has not lost anything, not even with a new connection
    a.write("Notiz");
    round(&la, &key, &a).await.unwrap();
    la.close().await;
    let la = Link::new(&a.secret, t.gateway.clone()).await.unwrap();
    round(&la, &key, &a).await.unwrap();

    // when they are gone, somebody new gets in
    open.iter().for_each(|c| c.close(0u32.into(), b""));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let t = server::invite(&store).unwrap().0;
    let lb = Link::new(&net::new_secret(), t.gateway.clone()).await.unwrap();
    lb.redeem(&t.code, &palace_id(&PalaceKey::generate()), "Neu").await.unwrap();
    la.close().await;
    lb.close().await;
    stranger.close().await;
    router.shutdown().await.ok();
}

/// The model behind an address may be swapped, and it may not be the only one there.
#[tokio::test(flavor = "multi_thread")]
async fn finds_the_model_that_can_listen() {
    let base = fake_ai().await;
    let ask = async |path: &str, model: &str| {
        let ai = AiServer { base_url: base.replace("/v1", path), model: model.into(), ..Default::default() };
        ai.transcribe(&silence(), None, std::time::Duration::from_secs(20)).await
    };
    let heard = Ok(("Diktiert, ?".to_string(), "klein".to_string()));
    assert_eq!(ask("/v1", "").await, heard);
    assert_eq!(ask("/v1", "gone").await, heard);
    assert_eq!(ask("/two/v1", "").await, heard);
    // set by hand and there: no other one is tried
    assert!(ask("/two/v1", "text").await.unwrap_err().contains("does not support"));
}

#[tokio::test(flavor = "multi_thread")]
async fn two_devices_that_never_meet() {
    let dir = Dir::new("meet");
    let store = Arc::new(Store::open(&dir.0).unwrap());
    let (router, _s) = server::start(config(&dir, &fake_ai().await), store.clone()).await.unwrap();
    let (a, b) = (Phone::new("a"), Phone::new("b"));
    let key = PalaceKey::generate();
    a.write("Nur auf A");

    // the first device, with the operator's invitation as text
    let t = Ticket::parse(&server::invite(&store).unwrap().0.to_text()).unwrap();
    let la = Link::new(&a.secret, t.gateway.clone()).await.unwrap();
    assert_eq!(la.pull(0).await.unwrap_err().code(), Some(ErrorCode::NotPaired));
    la.redeem(&t.code, &palace_id(&key), "Telefon").await.unwrap();
    round(&la, &key, &a).await.unwrap();

    // the second one, with a code of the first
    let (code, _) = la.new_code().await.unwrap();
    let t = Ticket::parse(&Ticket { gateway: t.gateway.clone(), code, key: Some(key.clone()) }.to_text()).unwrap();
    let key_b = t.key.clone().unwrap();
    let lb = Link::new(&b.secret, t.gateway.clone()).await.unwrap();
    assert!(!lb.join(&t.code, &palace_id(&key_b), "Rechner").await.unwrap());
    assert!(round(&lb, &key_b, &b).await.is_err(), "nothing before the first device has agreed");
    let waiting = la.devices().await.unwrap().into_iter().find(|d| d.waiting).unwrap();
    assert_eq!((waiting.name.as_str(), waiting.id.as_str()), ("Rechner", net::device_id(&b.secret).as_str()));
    la.decide(&waiting.id, true).await.unwrap();
    assert!(lb.join(&t.code, &palace_id(&key_b), "Rechner").await.unwrap());

    // A is gone while B works, then the other way round
    la.close().await;
    b.write("Nur auf B");
    round(&lb, &key_b, &b).await.unwrap();
    assert_eq!(b.titles(), ["Nur auf A", "Nur auf B"]);
    lb.close().await;
    let la = Link::new(&a.secret, t.gateway.clone()).await.unwrap();
    round(&la, &key, &a).await.unwrap();
    assert_eq!(a.titles(), b.titles());

    // the gateway holds nothing readable
    drop(store.pull(&net::device_id(&a.secret), 0).unwrap());
    for f in std::fs::read_dir(&dir.0).unwrap() {
        let bytes = std::fs::read(f.unwrap().path()).unwrap();
        assert!(!bytes.windows(7).any(|w| w == b"Nur auf"));
    }

    // news reach a waiting device at once
    let lb = Arc::new(Link::new(&b.secret, t.gateway.clone()).await.unwrap());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let w = lb.clone();
    let watcher = tokio::spawn(async move { w.watch(|e| { tx.send(e).ok(); }).await });
    let before = b.cursor();
    assert_eq!(rx.recv().await, Some(Event::Changes(before)));
    a.write("Live");
    round(&la, &key, &a).await.unwrap();
    let e = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap();
    assert!(matches!(e, Some(Event::Changes(n)) if n > before));
    round(&lb, &key_b, &b).await.unwrap();
    assert_eq!(b.titles().len(), 3);

    // AI: a server that ignores the format still yields a usable answer, free tasks are refused
    let schema = json!({ "type": "object", "required": ["title"] }).to_string();
    let (ready, _, models) = lb.ai_info().await.unwrap();
    assert!(ready && models == ["klein"]);
    let (json, _) = lb.ai("formulate", "Notiz", &schema, None).await.unwrap();
    assert_eq!(serde_json::from_str::<Value>(&json).unwrap()["title"], "Klempner");
    assert_eq!(lb.ai("shell", "x", &schema, None).await.unwrap_err().code(), Some(ErrorCode::Version));

    // speech: only recordings, and nothing that would break out of the form
    assert!(lb.dictation_ready().await.unwrap());
    assert_eq!(lb.transcribe(silence(), Some("de")).await.unwrap(), "Diktiert, deutsch");
    assert_eq!(lb.transcribe(silence(), None).await.unwrap(), "Diktiert, ?");
    lb.transcribe(silence(), Some("de\r\nx")).await.unwrap_err();
    lb.transcribe(b"kein Ton".to_vec(), None).await.unwrap_err();
    assert_eq!(lb.transcribe([silence(), vec![0; MAX_AUDIO]].concat(), None).await.unwrap_err().code(), Some(ErrorCode::Limit));

    // files: in pieces, encrypted, complete or not at all
    let file: Vec<u8> = (0..PIECE + 10).map(|i| (i % 251) as u8).collect();
    for (i, p) in file.chunks(PIECE).enumerate() {
        assert!(lb.get_part("bild", 0).await.unwrap().is_none());
        la.put_part("bild", i as u32, 2, key.seal_part("bild", i as u32, 2, p), Some("jpg")).await.unwrap();
    }
    let mut back = vec![];
    for i in 0..2 {
        let (sealed, n) = lb.get_part("bild", i).await.unwrap().unwrap();
        assert!(key_b.open_part("anderes", i, n, &sealed).is_none() && key_b.open_part("bild", i + 1, n, &sealed).is_none());
        back.extend(key_b.open_part("bild", i, n, &sealed).unwrap());
    }
    assert!(back == file);
    let s = lb.storage().await.unwrap();
    assert_eq!((s.list.len(), s.list[0].size, s.limit), (1, (file.len() + 2 * 40) as u64, 5 * 1024 * 1024));
    let big = key.seal_part("gross", 0, 9, &file[..PIECE]);
    let mut refused = None;
    for i in 0..9 {
        refused = la.put_part("gross", i, 9, big.clone(), None).await.err();
        if refused.is_some() { break }
    }
    assert_eq!(refused.unwrap().code(), Some(ErrorCode::Limit));
    la.drop_files(vec!["gross".into(), "bild".into()]).await.unwrap();
    assert_eq!(la.storage().await.unwrap().files, 0);

    // a colleague with the team code: own palace, same gateway, sees nothing of the others
    let (t, _) = server::team_code(&store, "", 1, 1).unwrap();
    let t = Ticket::parse(&t.to_text()).unwrap();
    let (d, key_d) = (Phone::new("d"), PalaceKey::generate());
    let ld = Link::new(&d.secret, t.gateway.clone()).await.unwrap();
    ld.redeem(&t.code, &palace_id(&key_d), "Kollege").await.unwrap();
    round(&ld, &key_d, &d).await.unwrap();
    assert!(d.titles().is_empty() && ld.devices().await.unwrap().len() == 1);
    assert!(ld.ai_info().await.unwrap().0);
    ld.close().await;

    // removed: the open connection ends, further requests are refused
    la.revoke(&net::device_id(&b.secret)).await.unwrap();
    let end = tokio::time::timeout(Duration::from_secs(20), watcher).await.unwrap().unwrap();
    assert_eq!(end.code(), Some(ErrorCode::NotPaired));
    let lb = Link::new(&b.secret, t.gateway.clone()).await.unwrap();
    assert_eq!(lb.pull(0).await.unwrap_err().code(), Some(ErrorCode::NotPaired));

    // all devices lost: recovery key and a new invitation bring everything back
    let c = Phone::new("c");
    let again = PalaceKey::from_recovery_text(&key.recovery_text()).unwrap();
    let inv = server::invite(&store).unwrap().0;
    let lc = Link::new(&c.secret, inv.gateway.clone()).await.unwrap();
    lc.redeem(&inv.code, &palace_id(&again), "Neues Telefon").await.unwrap();
    round(&lc, &again, &c).await.unwrap();
    assert_eq!(c.titles(), a.titles());

    for l in [&la, &lb, &lc] {
        l.close().await;
    }
    router.shutdown().await.ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn packing_restart_and_an_older_gateway_backup() {
    let dir = Dir::new("pack");
    let store = Arc::new(Store::open(&dir.0).unwrap());
    let (router, _s) = server::start(config(&dir, ""), store.clone()).await.unwrap();
    let id = router.endpoint().id();
    let (a, key) = (Phone::new("a"), PalaceKey::generate());
    let inv = server::invite(&store).unwrap().0;
    let la = Link::new(&a.secret, inv.gateway.clone()).await.unwrap();
    la.redeem(&inv.code, &palace_id(&key), "A").await.unwrap();
    for i in 0..205 {
        a.write(&format!("{i}"));
        round(&la, &key, &a).await.unwrap();
    }
    let me = net::device_id(&a.secret);
    let c = store.pull(&me, 0).unwrap();
    assert!(c.snapshot.is_some() && c.loose < 10, "packed: {} loose", c.loose);
    assert_eq!(la.ai("chat", "x", "{}", None).await.unwrap_err().code(), Some(ErrorCode::Ai));

    // a device that comes later gets all of it
    let (b, (code, _)) = (Phone::new("b"), la.new_code().await.unwrap());
    let lb = Link::new(&b.secret, inv.gateway.clone()).await.unwrap();
    lb.join(&code, &palace_id(&key), "B").await.unwrap();
    la.decide(&net::device_id(&b.secret), true).await.unwrap();
    round(&lb, &key, &b).await.unwrap();
    assert_eq!(b.titles().len(), 205);

    // the wrong key must not write anything into the palace of the device
    assert!(round(&lb, &PalaceKey::generate(), &Phone::new("x")).await.is_err());

    // the gateway was set back: the device sends everything once more
    store.rekey(&me, &palace_id(&key).replace(|_: char| true, "D")).unwrap();
    round(&la, &key, &a).await.unwrap();
    assert!(store.pull(&me, 0).unwrap().latest > 0);

    // same identity after a restart
    la.close().await;
    lb.close().await;
    router.shutdown().await.ok();
    drop(store);
    let (router, _s) = server::start(config(&dir, ""), Arc::new(Store::open(&dir.0).unwrap())).await.unwrap();
    assert_eq!(router.endpoint().id(), id);
    router.shutdown().await.ok();
}
