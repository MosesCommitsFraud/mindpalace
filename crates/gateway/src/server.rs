//! Answers the devices. Log lines carry time, device, request and duration, never contents.

use crate::config::Config;
use crate::store::{Refused, Store, TeamCode};
use anyhow::{Context, Result};
use iroh::Endpoint;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use mindpalace_link::proto::{self, ALPN, ErrorCode, Event, MAX_AUDIO, MAX_BATCH, MAX_PROMPT, MAX_SNAPSHOT, Reply, Request, VERSION};
use mindpalace_link::{Gateway, Ticket, net};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, broadcast};

/// The only questions the gateway passes on.
const TASKS: [&str; 7] = ["formulate", "chat", "summary", "steps", "structure", "merge", "check"];
const AI_AT_ONCE: usize = 8;
const AI_AT_ONCE_PER_DEVICE: usize = 2;
const AI_TIMEOUT: Duration = Duration::from_secs(300);
const DICTATION_TIMEOUT: Duration = Duration::from_secs(120);
/// A device that is removed from another process loses its open connection after this time at the latest.
const RECHECK: Duration = Duration::from_secs(15);
/// Whoever knows the address can connect, paired or not. Strangers get a few places of their own, so that they cannot
/// take the gateway away from the devices, and little time: they only have a code to say.
const STRANGERS: usize = 64;
const STRANGER_IDLE: Duration = Duration::from_secs(60);
const STRANGER_REQUEST: Duration = Duration::from_secs(10);

struct Usage {
    slots: Arc<Semaphore>,
    recent: Vec<Instant>,
}

pub struct Server {
    pub config: Config,
    pub store: Arc<Store>,
    news: broadcast::Sender<(String, Event)>,
    ai_slots: Semaphore,
    strangers: Arc<Semaphore>,
    usage: Mutex<HashMap<String, Usage>>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Server")
    }
}

/// The gateway's own key: created at the first start, readable by its user only.
fn secret(dir: &Path) -> Result<[u8; 32]> {
    let path = dir.join("gateway.key");
    match std::fs::read(&path) {
        Ok(b) => return b.try_into().map_err(|_| anyhow::anyhow!("{} is damaged", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    }
    let key = net::new_secret();
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&path).with_context(|| format!("writing {}", path.display()))?;
    f.write_all(&key)?;
    f.sync_all()?;
    Ok(key)
}

pub fn log(text: std::fmt::Arguments) {
    eprintln!("{} {text}", utc(crate::store::now()));
}

/// Seconds since 1970 as "2026-01-31T12:00:00Z".
pub fn utc(secs: i64) -> String {
    let (days, s) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // civil_from_days, Howard Hinnant
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

/// Without a relay the devices only know the address from their invitation, so the port has to stay the same.
async fn bind(key: &[u8; 32], config: &Config, store: &Store) -> Result<Endpoint> {
    let on = async |port| net::bind_to(key, config.reach, config.relay.as_deref(), vec![ALPN.to_vec()], port).await.map_err(anyhow::Error::msg);
    if config.reach != net::Reach::Direct {
        return on(0).await;
    }
    let port = match store.meta(PORT)?.and_then(|p| p.parse().ok()) {
        Some(p) => p,
        None => match last_port(store)? {
            Some(p) => p,
            // chosen here and not by iroh, which would take a different one for IPv6
            None => std::net::UdpSocket::bind(("0.0.0.0", 0))?.local_addr()?.port(),
        },
    };
    // kept even if it is taken this time: the devices know it
    store.set_meta(PORT, &port.to_string())?;
    match on(port).await {
        Ok(e) => Ok(e),
        Err(e) => {
            log(format_args!("UDP port {port} is not free ({e}). Using another one: paired devices do not find the gateway until it is started again with port {port} free"));
            on(0).await
        }
    }
}

/// Versions up to 0.6.0 did not keep the port, but the address of their last run is there.
fn last_port(store: &Store) -> Result<Option<u16>> {
    let Some(g) = store.meta(ADDRESS)?.and_then(|a| serde_json::from_str::<Gateway>(&a).ok()) else { return Ok(None) };
    let v4: Vec<std::net::SocketAddrV4> = g.addrs.iter().filter_map(|a| a.parse().ok()).collect();
    // a public address may be the router's, with a port of its own
    let own = v4.iter().find(|a| a.ip().is_private()).or(v4.first());
    Ok(own.filter(|_| g.reach == net::Reach::Direct).map(|a| a.port()))
}

/// Starts answering. Dropping the router ends it.
pub async fn start(config: Config, store: Arc<Store>) -> Result<(Router, Arc<Server>)> {
    let key = secret(&config.data)?;
    let endpoint = bind(&key, &config, &store).await?;
    let server = Arc::new(Server { store, news: broadcast::channel(256).0, ai_slots: Semaphore::new(AI_AT_ONCE), strangers: Arc::new(Semaphore::new(STRANGERS)), usage: Mutex::default(), config });
    let router = Router::builder(endpoint.clone()).accept(ALPN, Handler(server.clone())).spawn();
    if server.config.reach != net::Reach::Direct && tokio::time::timeout(Duration::from_secs(20), endpoint.online()).await.is_err() {
        log(format_args!("no relay reached yet, still trying; is outgoing HTTPS allowed?"));
    }
    server.publish(&endpoint)?;
    // the address changes with the network; invitations need the current one
    let (s, e) = (Arc::downgrade(&server), endpoint);
    // ends with the endpoint, or it would keep the port from the next start
    tokio::spawn(e.closed().run_until(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let Some(s) = s.upgrade() else { return };
            s.publish(&e).ok();
        }
    }));
    Ok((router, server))
}

const ADDRESS: &str = "address";
/// The UDP port, kept only without a relay.
const PORT: &str = "port";

impl Server {
    fn publish(&self, e: &Endpoint) -> Result<()> {
        let g = Gateway::from_addr(&e.addr(), self.config.reach);
        self.store.set_meta(ADDRESS, &serde_json::to_string(&g)?)
    }

    fn tell(&self, palace: &str, e: Event) {
        self.news.send((palace.into(), e)).ok();
    }

    async fn answer(&self, device: &str, req: Request) -> Result<Reply, Refused> {
        let s = &self.store;
        Ok(match req {
            Request::Redeem { code, palace, name } => {
                s.redeem(device, &code, &palace, &name)?;
                self.tell(&palace, Event::Devices);
                Reply::Done
            }
            Request::Join { code, palace, name } => {
                if s.join(device, &code, &palace, &name)? {
                    Reply::Done
                } else {
                    self.tell(&palace, Event::Devices);
                    Reply::Waiting
                }
            }
            Request::NewCode => {
                let (code, secs) = s.new_code(device)?;
                Reply::Code { code, expires_in: secs as u64 }
            }
            Request::Decide { device: other, accept } => {
                s.decide(device, &other, accept)?;
                self.tell(&s.palace_of(device)?, Event::Devices);
                Reply::Done
            }
            Request::Devices => Reply::Devices(s.devices(device)?),
            Request::Revoke { device: other } => {
                let palace = s.palace_of(device)?;
                s.revoke(device, &other)?;
                self.tell(&palace, Event::Devices);
                Reply::Done
            }
            Request::Forget => {
                let palace = s.palace_of(device)?;
                s.forget(device)?;
                self.tell(&palace, Event::Devices);
                Reply::Done
            }
            Request::Rekey { palace: new } => {
                let palace = s.palace_of(device)?;
                s.rekey(device, &new)?;
                self.tell(&palace, Event::Devices);
                Reply::Done
            }
            Request::Push { data } => {
                if data.len() > MAX_BATCH {
                    return Err(Refused(ErrorCode::Limit, "4 MB".into()));
                }
                let (palace, seq) = s.push(device, &data)?;
                self.tell(&palace, Event::Changes(seq));
                Reply::Stored { seq }
            }
            Request::Pull { after } => Reply::Changes(s.pull(device, after)?),
            Request::Snapshot { upto, data } => {
                if data.len() > MAX_SNAPSHOT {
                    return Err(Refused(ErrorCode::Limit, "64 MB".into()));
                }
                s.snapshot(device, upto, &data)?;
                Reply::Done
            }
            Request::AiInfo => {
                s.palace_of(device)?;
                let ready = self.config.has_ai();
                let models = if ready { self.config.ai.models().await.unwrap_or_default() } else { vec![] };
                Reply::AiInfo { ready, model: self.config.ai.model.clone(), models }
            }
            Request::Ai { task, prompt, schema, model } => {
                s.palace_of(device)?;
                self.ask(device, &task, &prompt, &schema, model.as_deref()).await?
            }
            Request::Storage => Reply::Storage(s.storage(device, self.config.storage_limit)?),
            Request::PutPart { file, part, parts, data, kind } => {
                s.put_part(device, &file, part, parts, &data, kind.as_deref(), self.config.storage_limit)?;
                Reply::Done
            }
            Request::GetPart { file, part } => {
                let (parts, data) = s.part(device, &file, part)?.unwrap_or_default();
                Reply::Part { parts, data }
            }
            Request::DropFiles { files } => {
                s.drop_files(device, &files)?;
                Reply::Done
            }
            Request::DictationInfo => {
                s.palace_of(device)?;
                Reply::Dictation { ready: self.config.has_dictation() }
            }
            Request::Transcribe { audio, language } => {
                s.palace_of(device)?;
                self.transcribe(device, &audio, language.as_deref()).await?
            }
            Request::DescribeFiles { files } => {
                s.describe_files(device, &files)?;
                Reply::Done
            }
            Request::Introduce { name } => {
                s.introduce(device, &name)?;
                Reply::Done
            }
            Request::Watch => return Err(Refused(ErrorCode::Internal, "watch".into())),
        })
    }

    async fn ask(&self, device: &str, task: &str, prompt: &str, schema: &str, model: Option<&str>) -> Result<Reply, Refused> {
        if !self.config.has_ai() {
            return Err(Refused(ErrorCode::Ai, "Am Gateway ist keine KI eingerichtet (AI_BASE_URL). / No AI is set up at the gateway.".into()));
        }
        if !TASKS.contains(&task) {
            return Err(Refused(ErrorCode::Version, String::new()));
        }
        if prompt.len() > MAX_PROMPT || schema.len() > 64 * 1024 {
            return Err(Refused(ErrorCode::Limit, "1 MB".into()));
        }
        let schema = serde_json::from_str(schema)?;
        let own = self.slots_of(device)?;
        let _own = own.acquire().await?;
        let _slot = self.ai_slots.acquire().await?;
        let a = self.config.ai.ask(task, prompt, &schema, model, AI_TIMEOUT).await.map_err(|e| Refused(ErrorCode::Ai, e))?;
        Ok(Reply::Ai { json: a.data.to_string(), model: Some(a.model) })
    }

    /// The recording is passed on and forgotten: it is neither stored nor logged.
    async fn transcribe(&self, device: &str, audio: &[u8], language: Option<&str>) -> Result<Reply, Refused> {
        if !self.config.has_dictation() {
            return Err(Refused(ErrorCode::Ai, "Am Gateway ist kein Sprachmodell eingerichtet (DICTATION_BASE_URL). / No speech model is set up at the gateway.".into()));
        }
        if audio.len() > MAX_AUDIO {
            return Err(Refused(ErrorCode::Limit, "20 MB".into()));
        }
        // it becomes a field of the form that goes to the model
        if !audio.starts_with(b"RIFF") || language.is_some_and(|l| l.len() > 8 || !l.chars().all(|c| c.is_ascii_alphabetic() || c == '-')) {
            return Err(Refused(ErrorCode::Internal, "WAV".into()));
        }
        let own = self.slots_of(device)?;
        let _own = own.acquire().await?;
        let _slot = self.ai_slots.acquire().await?;
        let (text, _) = self.config.dictation.transcribe(audio, language, DICTATION_TIMEOUT).await.map_err(|e| Refused(ErrorCode::Ai, e))?;
        Ok(Reply::Text { text })
    }

    /// Counts a request to a model and returns the device's own slots; AI and dictation share them.
    fn slots_of(&self, device: &str) -> Result<Arc<Semaphore>, Refused> {
        let most = self.store.settings().map_err(|e| Refused(ErrorCode::Internal, e.to_string()))?.ai_per_hour.unwrap_or(crate::admin::AI_PER_HOUR);
        let mut usage = self.usage.lock().unwrap_or_else(|e| e.into_inner());
        let u = usage.entry(device.into()).or_insert_with(|| Usage { slots: Arc::new(Semaphore::new(AI_AT_ONCE_PER_DEVICE)), recent: vec![] });
        u.recent.retain(|t| t.elapsed() < Duration::from_secs(3600));
        if u.recent.len() >= most {
            return Err(Refused(ErrorCode::Limit, format!("{most}/h")));
        }
        u.recent.push(Instant::now());
        Ok(u.slots.clone())
    }

    async fn stream(&self, device: &str, mut tx: SendStream, mut rx: RecvStream) -> std::io::Result<()> {
        let known = self.store.palace_of(device).is_ok();
        let request = proto::receive_request(&mut rx, known);
        let env = if known { request.await? } else { tokio::time::timeout(STRANGER_REQUEST, request).await?? };
        let name = request_name(&env.req);
        let started = Instant::now();
        let err = |r: Refused| Reply::Error { code: r.0, text: r.1 };
        if env.v != VERSION {
            proto::send(&mut tx, &err(Refused(ErrorCode::Version, String::new()))).await?;
        } else if matches!(env.req, Request::Watch) {
            self.watch(device, &mut tx).await?;
        } else {
            let ai = matches!(env.req, Request::Ai { .. } | Request::Transcribe { .. });
            // a device that gives up on a question ends it at the AI server as well
            let result = tokio::select! {
                r = self.answer(device, env.req) => r,
                _ = tx.stopped(), if ai => { log(format_args!("{} {name} cancelled", short(device))); return Ok(()) }
            };
            let outcome = match &result {
                Ok(_) => "ok".into(),
                Err(Refused(c, _)) => format!("{c:?}"),
            };
            log(format_args!("{} {name} {outcome} {} ms", short(device), started.elapsed().as_millis()));
            self.store.seen(device);
            proto::send(&mut tx, &result.unwrap_or_else(err)).await?;
        }
        tx.finish().map_err(std::io::Error::other)
    }

    async fn watch(&self, device: &str, tx: &mut SendStream) -> std::io::Result<()> {
        // listen first, then read the number: nothing slips through in between
        let mut news = self.news.subscribe();
        let mut last = None;
        loop {
            let (palace, latest) = match self.store.latest(device) {
                Ok(x) => x,
                Err(Refused(code, _)) => return proto::send(tx, &Err::<Event, _>(code)).await,
            };
            if last != Some(latest) {
                last = Some(latest);
                proto::send(tx, &Ok::<_, ErrorCode>(Event::Changes(latest))).await?;
            }
            let next = tokio::select! {
                n = news.recv() => n,
                _ = tokio::time::sleep(RECHECK) => continue,
                _ = tx.stopped() => return Ok(()),
            };
            match next {
                Ok((p, Event::Devices)) if p == palace => {
                    // removed itself just now: the next look at the store says so
                    if self.store.palace_of(device).is_ok() {
                        proto::send(tx, &Ok::<_, ErrorCode>(Event::Devices)).await?;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return Ok(()),
                // missed some, or a change: look at the number again
                _ => {}
            }
        }
    }
}

fn short(device: &str) -> &str {
    &device[..device.len().min(10)]
}

fn request_name(r: &Request) -> &'static str {
    match r {
        Request::Redeem { .. } => "redeem",
        Request::Join { .. } => "join",
        Request::NewCode => "new-code",
        Request::Decide { .. } => "decide",
        Request::Devices => "devices",
        Request::Revoke { .. } => "revoke",
        Request::Forget => "forget",
        Request::Rekey { .. } => "rekey",
        Request::Push { .. } => "push",
        Request::Pull { .. } => "pull",
        Request::Snapshot { .. } => "snapshot",
        Request::Watch => "watch",
        Request::AiInfo => "ai-info",
        Request::Ai { .. } => "ai",
        Request::Storage => "storage",
        Request::PutPart { .. } => "put-part",
        Request::GetPart { .. } => "get-part",
        Request::DropFiles { .. } => "drop-files",
        Request::DictationInfo => "dictation-info",
        Request::Transcribe { .. } => "transcribe",
        Request::DescribeFiles { .. } => "describe-files",
        Request::Introduce { .. } => "introduce",
    }
}

#[derive(Debug, Clone)]
struct Handler(Arc<Server>);

impl ProtocolHandler for Handler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let device = conn.remote_id().to_string();
        let open = Arc::new(Semaphore::new(16));
        let paired = || self.0.store.palace_of(&device).is_ok();
        let mut place = None;
        if !paired() {
            let Ok(p) = self.0.strangers.clone().try_acquire_owned() else {
                conn.close(2u32.into(), b"too many strangers");
                return Ok(());
            };
            place = Some(p);
        }
        loop {
            let next = if place.is_some() { tokio::time::timeout(STRANGER_IDLE, conn.accept_bi()).await } else { Ok(conn.accept_bi().await) };
            // let in meanwhile: no stranger any more
            if place.is_some() && paired() {
                place = None;
            }
            let (tx, rx) = match next {
                Ok(Ok(s)) => s,
                Ok(Err(_)) => break,
                Err(_) if place.is_none() => continue,
                Err(_) => {
                    conn.close(0u32.into(), b"");
                    break;
                }
            };
            let Ok(slot) = open.clone().try_acquire_owned() else {
                conn.close(1u32.into(), b"too many requests at once");
                break;
            };
            let (s, d) = (self.0.clone(), device.clone());
            tokio::spawn(async move {
                let _slot = slot;
                // a connection that breaks is normal for a phone
                s.stream(&d, tx, rx).await.ok();
            });
        }
        Ok(())
    }
}

/// An invitation for the first device of a palace; works from another process than the server's, too.
pub fn invite(store: &Store) -> Result<(Ticket, i64)> {
    let gateway = address(store)?;
    let (code, secs) = store.invitation()?;
    Ok((Ticket { gateway, code, key: None }, secs))
}

/// One code for several people, each with a palace of their own. To the app it is an ordinary invitation.
pub fn team_code(store: &Store, label: &str, people: i64, days: i64) -> Result<(Ticket, TeamCode)> {
    let gateway = address(store)?;
    let (code, t) = store.team_code(label, people, days)?;
    Ok((Ticket { gateway, code, key: None }, t))
}

/// A team code once more, for those who come later.
pub fn team_code_again(store: &Store, id: &str) -> Result<(Ticket, TeamCode)> {
    let gateway = address(store)?;
    let (code, t) = store.team_code_text(id)?;
    Ok((Ticket { gateway, code, key: None }, t))
}

fn address(store: &Store) -> Result<Gateway> {
    let g = store.meta(ADDRESS)?.context("the gateway has not run yet; start it first (gateway serve)")?;
    Ok(serde_json::from_str(&g)?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(super::utc(1_798_545_599), "2026-12-29T11:59:59Z");
    }
}
