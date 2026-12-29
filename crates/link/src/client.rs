//! The device's side of the connection.

use crate::net::{self, Gateway};
use crate::proto::{self, ALPN, Changes, Device, Envelope, ErrorCode, Event, Reply, Request, Storage, VERSION};
use iroh::Endpoint;
use iroh::endpoint::Connection;
use std::time::Duration;
use tokio::sync::Mutex;

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum LinkError {
    /// No way to the gateway right now; trying again later helps.
    #[error("{0}")]
    Offline(String),
    #[error("{text}")]
    Refused { code: ErrorCode, text: String },
    /// What arrived cannot be opened with this device's key.
    #[error("{0}")]
    Key(String),
}

impl LinkError {
    pub fn code(&self) -> Option<ErrorCode> {
        match self {
            LinkError::Refused { code, .. } => Some(*code),
            _ => None,
        }
    }
}

fn offline(e: impl std::fmt::Display) -> LinkError {
    LinkError::Offline(trf!("Das Gateway ist nicht erreichbar ({e}).", "The gateway can't be reached ({e})."))
}

fn refused(code: ErrorCode, text: String) -> LinkError {
    let text = match code {
        ErrorCode::NotPaired => tr!("Dieses Gerät ist nicht mehr gekoppelt.", "This device is no longer paired.").into(),
        ErrorCode::BadCode => tr!("Der Code gilt nicht mehr. Er ist abgelaufen, zurückgezogen oder schon benutzt.", "The code is no longer valid. It has expired, was withdrawn or already used.").into(),
        ErrorCode::Version => tr!("App und Gateway passen nicht zusammen. Bitte beide aktualisieren.", "App and gateway do not match. Please update both.").into(),
        ErrorCode::Limit => trf!("Das Gateway hat eine Grenze erreicht ({text}).", "The gateway has reached a limit ({text})."),
        ErrorCode::Ai => text,
        ErrorCode::Internal => trf!("Fehler im Gateway ({text}).", "Error in the gateway ({text})."),
    };
    LinkError::Refused { code, text }
}

const CONNECT: Duration = Duration::from_secs(20);
const ANSWER: Duration = Duration::from_secs(60);
/// A model on one's own computer may take its time.
const AI_ANSWER: Duration = Duration::from_secs(330);

pub struct Link {
    endpoint: Endpoint,
    gateway: Gateway,
    conn: Mutex<Option<Connection>>,
    /// The name this connection has already told the gateway.
    told: Mutex<Option<String>>,
}

impl Link {
    /// Prepares the connection; it is made with the first request.
    pub async fn new(secret: &[u8; 32], gateway: Gateway) -> Result<Self, LinkError> {
        let endpoint = net::bind(secret, gateway.reach, gateway.relay.as_deref(), vec![]).await.map_err(offline)?;
        Ok(Self { endpoint, gateway, conn: Mutex::new(None), told: Mutex::new(None) })
    }

    pub async fn close(&self) {
        self.endpoint.close().await;
    }

    /// The device changed networks or woke up.
    pub async fn network_changed(&self) {
        self.endpoint.network_change().await;
    }

    /// Whether data currently goes directly or over the relay; None without a connection.
    pub async fn is_direct(&self) -> Option<bool> {
        let conn = self.conn.lock().await;
        let paths = conn.as_ref()?.paths();
        paths.iter().find(|p| p.is_selected()).map(|p| p.is_ip())
    }

    async fn connection(&self) -> Result<Connection, LinkError> {
        let mut slot = self.conn.lock().await;
        if let Some(c) = slot.as_ref().filter(|c| c.close_reason().is_none()) {
            return Ok(c.clone());
        }
        let addr = self.gateway.addr().ok_or_else(|| offline("address"))?;
        let c = tokio::time::timeout(CONNECT, self.endpoint.connect(addr, ALPN))
            .await
            .map_err(|_| offline(tr!("keine Antwort", "no answer")))?
            .map_err(offline)?;
        *slot = Some(c.clone());
        // it may be a newer gateway by now
        *self.told.lock().await = None;
        Ok(c)
    }

    async fn drop_connection(&self) {
        if let Some(c) = self.conn.lock().await.take() {
            c.close(0u32.into(), b"");
        }
    }

    async fn call(&self, req: Request) -> Result<Reply, LinkError> {
        let wait = if matches!(req, Request::Ai { .. } | Request::Transcribe { .. }) { AI_ANSWER } else { ANSWER };
        let new = req.is_new();
        let msg = Envelope { v: VERSION, req };
        let work = async {
            let c = self.connection().await?;
            let (mut s, mut r) = c.open_bi().await.map_err(offline)?;
            proto::send(&mut s, &msg).await.map_err(offline)?;
            s.finish().map_err(offline)?;
            match proto::receive_reply::<Reply>(&mut r).await {
                // an older gateway drops the stream but keeps the connection
                Err(_) if new && c.close_reason().is_none() => Ok(Reply::Error { code: ErrorCode::Version, text: String::new() }),
                r => r.map_err(offline),
            }
        };
        match tokio::time::timeout(wait, work).await {
            Ok(Ok(Reply::Error { code, text })) => Err(refused(code, text)),
            Ok(Ok(r)) => Ok(r),
            Ok(Err(e)) => {
                self.drop_connection().await;
                Err(e)
            }
            Err(_) => {
                self.drop_connection().await;
                Err(offline(tr!("keine Antwort", "no answer")))
            }
        }
    }

    fn odd<T>() -> Result<T, LinkError> {
        Err(refused(ErrorCode::Version, String::new()))
    }

    async fn done(&self, req: Request) -> Result<(), LinkError> {
        match self.call(req).await? {
            Reply::Done => Ok(()),
            _ => Self::odd(),
        }
    }

    pub async fn redeem(&self, code: &str, palace: &str, name: &str) -> Result<(), LinkError> {
        *self.told.lock().await = None;
        self.done(Request::Redeem { code: code.into(), palace: palace.into(), name: name.into() }).await
    }

    /// True once the other device has agreed; ask again until then.
    pub async fn join(&self, code: &str, palace: &str, name: &str) -> Result<bool, LinkError> {
        *self.told.lock().await = None;
        match self.call(Request::Join { code: code.into(), palace: palace.into(), name: name.into() }).await? {
            Reply::Done => Ok(true),
            Reply::Waiting => Ok(false),
            _ => Self::odd(),
        }
    }

    /// A code for one more device and the seconds it is valid.
    pub async fn new_code(&self) -> Result<(String, u64), LinkError> {
        match self.call(Request::NewCode).await? {
            Reply::Code { code, expires_in } => Ok((code, expires_in)),
            _ => Self::odd(),
        }
    }

    pub async fn decide(&self, device: &str, accept: bool) -> Result<(), LinkError> {
        self.done(Request::Decide { device: device.into(), accept }).await
    }

    pub async fn devices(&self) -> Result<Vec<Device>, LinkError> {
        match self.call(Request::Devices).await? {
            Reply::Devices(d) => Ok(d),
            _ => Self::odd(),
        }
    }

    pub async fn revoke(&self, device: &str) -> Result<(), LinkError> {
        self.done(Request::Revoke { device: device.into() }).await
    }

    pub async fn forget(&self) -> Result<(), LinkError> {
        self.done(Request::Forget).await
    }

    pub async fn rekey(&self, palace: &str) -> Result<(), LinkError> {
        self.done(Request::Rekey { palace: palace.into() }).await
    }

    pub async fn push(&self, data: Vec<u8>) -> Result<u64, LinkError> {
        match self.call(Request::Push { data }).await? {
            Reply::Stored { seq } => Ok(seq),
            _ => Self::odd(),
        }
    }

    pub async fn pull(&self, after: u64) -> Result<Changes, LinkError> {
        match self.call(Request::Pull { after }).await? {
            Reply::Changes(c) => Ok(c),
            _ => Self::odd(),
        }
    }

    pub async fn snapshot(&self, upto: u64, data: Vec<u8>) -> Result<(), LinkError> {
        self.done(Request::Snapshot { upto, data }).await
    }

    /// Whether an AI is set up, its default model and the models to choose from.
    pub async fn ai_info(&self) -> Result<(bool, String, Vec<String>), LinkError> {
        match self.call(Request::AiInfo).await? {
            Reply::AiInfo { ready, model, models } => Ok((ready, model, models)),
            _ => Self::odd(),
        }
    }

    /// Dropping the future cancels the request at the gateway as well.
    pub async fn ai(&self, task: &str, prompt: &str, schema: &str, model: Option<&str>) -> Result<(String, Option<String>), LinkError> {
        match self.call(Request::Ai { task: task.into(), prompt: prompt.into(), schema: schema.into(), model: model.map(String::from) }).await? {
            Reply::Ai { json, model } => Ok((json, model)),
            _ => Self::odd(),
        }
    }

    /// Whether the gateway turns speech into text. Refused with `Version` by a gateway before 0.3.
    pub async fn dictation_ready(&self) -> Result<bool, LinkError> {
        match self.call(Request::DictationInfo).await? {
            Reply::Dictation { ready } => Ok(ready),
            _ => Self::odd(),
        }
    }

    /// Dropping the future cancels the request at the gateway as well.
    pub async fn transcribe(&self, audio: Vec<u8>, language: Option<&str>) -> Result<String, LinkError> {
        match self.call(Request::Transcribe { audio, language: language.map(String::from) }).await? {
            Reply::Text { text } => Ok(text),
            _ => Self::odd(),
        }
    }

    /// Refused with `Version` by a gateway before 0.2, like all requests about files.
    pub async fn storage(&self) -> Result<Storage, LinkError> {
        match self.call(Request::Storage).await? {
            Reply::Storage(s) => Ok(s),
            _ => Self::odd(),
        }
    }

    pub async fn put_part(&self, file: &str, part: u32, parts: u32, data: Vec<u8>, kind: Option<&str>) -> Result<(), LinkError> {
        self.done(Request::PutPart { file: file.into(), part, parts, data, kind: kind.map(Into::into) }).await
    }

    /// Tells the kinds of files that are stored already. Refused with `Version` by a gateway before 0.4.
    pub async fn describe_files(&self, files: Vec<(String, String)>) -> Result<(), LinkError> {
        self.done(Request::DescribeFiles { files }).await
    }

    /// Tells the operator whose palace this is, once per connection and when it changes. A gateway before 0.5 cannot
    /// note it, which is no reason to ask it again and again.
    pub async fn introduce(&self, name: String) -> Result<(), LinkError> {
        if self.told.lock().await.as_ref() == Some(&name) {
            return Ok(());
        }
        match self.done(Request::Introduce { name: name.clone() }).await {
            // without the name everything else still works
            Ok(()) | Err(LinkError::Refused { .. }) => {}
            Err(e) => return Err(e),
        }
        *self.told.lock().await = Some(name);
        Ok(())
    }

    /// The encrypted piece and how many the file has; None when the gateway does not have it.
    pub async fn get_part(&self, file: &str, part: u32) -> Result<Option<(Vec<u8>, u32)>, LinkError> {
        match self.call(Request::GetPart { file: file.into(), part }).await? {
            Reply::Part { parts: 0, .. } => Ok(None),
            Reply::Part { parts, data } => Ok(Some((data, parts))),
            _ => Self::odd(),
        }
    }

    pub async fn drop_files(&self, files: Vec<String>) -> Result<(), LinkError> {
        self.done(Request::DropFiles { files }).await
    }

    /// Reports news until the connection ends; returns why it did.
    pub async fn watch(&self, mut on: impl FnMut(Event)) -> LinkError {
        let work = async {
            let c = self.connection().await?;
            let (mut s, mut r) = c.open_bi().await.map_err(offline)?;
            proto::send(&mut s, &Envelope { v: VERSION, req: Request::Watch }).await.map_err(offline)?;
            s.finish().map_err(offline)?;
            loop {
                match proto::receive_reply::<Result<Event, ErrorCode>>(&mut r).await.map_err(offline)? {
                    Ok(e) => on(e),
                    Err(code) => return Err::<(), _>(refused(code, String::new())),
                }
            }
        };
        let e = work.await.expect_err("the loop only ends with an error");
        self.drop_connection().await;
        e
    }
}
