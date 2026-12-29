//! The messages between device and gateway: CBOR, each with its length in front. Every request has its own stream.

use iroh::endpoint::{RecvStream, SendStream};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub const ALPN: &[u8] = b"mindpalace/1";
/// Raised when the meaning of a message changes. New optional fields and requests do not need it.
pub const VERSION: u16 = 1;

/// One portion of encrypted changes.
pub const MAX_BATCH: usize = 4 * 1024 * 1024;
/// The whole encrypted palace.
pub const MAX_SNAPSHOT: usize = 64 * 1024 * 1024;
pub const MAX_PROMPT: usize = 1024 * 1024;
/// A dictated recording: ten minutes of 16 kHz, 16 bit, mono.
pub const MAX_AUDIO: usize = 20 * 1024 * 1024;
/// Files travel in pieces of this size, each encrypted on its own: nobody has to hold a whole file in memory.
pub const PIECE: usize = 1024 * 1024;
/// One encrypted piece.
pub const MAX_PART: usize = PIECE + 64;
pub const MAX_PARTS: u32 = 100;
const MAX_REQUEST: usize = MAX_SNAPSHOT + 64 * 1024;
const MAX_REPLY: usize = MAX_SNAPSHOT + 64 * 1024;

#[derive(Debug, Serialize, Deserialize)]
pub struct Envelope {
    pub v: u16,
    pub req: Request,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    /// The operator's invitation: starts a palace here, or brings a device back to one it has the key of.
    Redeem { code: String, palace: String, name: String },
    /// A code another device showed. Answered with `Waiting` until that device has agreed.
    Join { code: String, palace: String, name: String },
    /// A short-lived code for one more device.
    NewCode,
    Decide { device: String, accept: bool },
    Devices,
    /// Removes a device; one's own is allowed.
    Revoke { device: String },
    /// Deletes everything the gateway holds of this palace, its devices included.
    Forget,
    /// Starts over with a new key: other devices are removed, the stored data is dropped.
    Rekey { palace: String },
    Push { #[serde(with = "serde_bytes")] data: Vec<u8> },
    /// Everything after a number.
    Pull { after: u64 },
    /// The whole state up to a number; replaces everything up to there.
    Snapshot { upto: u64, #[serde(with = "serde_bytes")] data: Vec<u8> },
    /// Keeps the stream open and reports news.
    Watch,
    AiInfo,
    Ai { task: String, prompt: String, schema: String, model: Option<String> },
    /// How much room the palace takes, and its files. This and the following exist since gateway 0.2.
    Storage,
    /// One encrypted piece of a file, in order from 0.
    PutPart {
        file: String,
        part: u32,
        parts: u32,
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
        /// What the file is, from [`crate::kind::of`], for the operator's overview. Never the name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
    },
    GetPart { file: String, part: u32 },
    DropFiles { files: Vec<String> },
    /// Whether a speech model is set up. This and the following exist since gateway 0.3.
    DictationInfo,
    /// Turns a recording (WAV) into text. `language`: "de", "en"; without it the model decides.
    Transcribe { #[serde(with = "serde_bytes")] audio: Vec<u8>, language: Option<String> },
    /// The kinds of files uploaded earlier: id and [`crate::kind::of`]. Since gateway 0.4.
    DescribeFiles { files: Vec<(String, String)> },
    /// Whose palace this is, for the operator: the name of the person marked as "Ich", or empty. Since gateway 0.5.
    Introduce { name: String },
}

impl Request {
    /// Older gateways cannot read these and end the stream without an answer.
    pub fn is_new(&self) -> bool {
        matches!(self, Self::Storage | Self::PutPart { .. } | Self::GetPart { .. } | Self::DropFiles { .. } | Self::DescribeFiles { .. } | Self::Introduce { .. } | Self::DictationInfo | Self::Transcribe { .. })
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    Done,
    Waiting,
    Code { code: String, expires_in: u64 },
    Devices(Vec<Device>),
    Stored { seq: u64 },
    Changes(Changes),
    AiInfo { ready: bool, model: String, models: Vec<String> },
    Ai { json: String, model: Option<String> },
    Storage(Storage),
    /// `parts` is 0 when the gateway does not have the file (yet).
    Part { parts: u32, #[serde(with = "serde_bytes")] data: Vec<u8> },
    Dictation { ready: bool },
    Text { text: String },
    Error { code: ErrorCode, text: String },
}

/// All sizes in bytes, as they lie encrypted at the gateway.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Storage {
    pub entries: u64,
    pub files: u64,
    /// How much entries and files may take together.
    pub limit: u64,
    pub list: Vec<StoredFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredFile {
    pub id: String,
    pub size: u64,
    pub added: i64,
    /// Pieces that have arrived, and how many there are.
    pub have: u32,
    pub parts: u32,
    /// From [`crate::kind::of`]; empty when no device has said it.
    #[serde(default)]
    pub kind: String,
    /// Deleted by the operator: not to be uploaded again. `size` is what it was; it takes no room any more. `have` is then larger than `parts`, so that devices that do
    /// not know this field neither upload the file nor take it for stored.
    #[serde(default)]
    pub removed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Changes {
    /// The whole state up to a number, when the changes before it are gone.
    pub snapshot: Option<Sealed>,
    pub batches: Vec<Sealed>,
    /// The highest number the gateway has.
    pub latest: u64,
    /// How much has piled up since the last snapshot.
    pub loose: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sealed {
    pub seq: u64,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub added: i64,
    pub seen: i64,
    /// Waits for a paired device to agree.
    pub waiting: bool,
    /// The device that asks.
    pub this: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// There are changes up to this number.
    Changes(u64),
    /// A device wants to join, or the list has changed.
    Devices,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    /// The gateway does not know this device (any more).
    NotPaired,
    /// The code is wrong, used or out of date.
    BadCode,
    /// The other side speaks another version.
    Version,
    /// Too much, too large or too often.
    Limit,
    /// No AI is set up at the gateway, or it failed; the text says why.
    Ai,
    Internal,
}

pub async fn send<T: Serialize>(s: &mut SendStream, msg: &T) -> std::io::Result<()> {
    let mut buf = vec![0; 4];
    ciborium::into_writer(msg, &mut buf).map_err(std::io::Error::other)?;
    let len = (buf.len() - 4) as u32;
    buf[..4].copy_from_slice(&len.to_be_bytes());
    s.write_all(&buf).await.map_err(std::io::Error::other)
}

async fn receive<T: DeserializeOwned>(r: &mut RecvStream, max: usize) -> std::io::Result<T> {
    let mut len = [0; 4];
    r.read_exact(&mut len).await.map_err(std::io::Error::other)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > max {
        return Err(std::io::Error::other("message too large"));
    }
    // grows with what really arrives, not with what was announced
    let mut buf = Vec::with_capacity(len.min(64 * 1024));
    while buf.len() < len {
        let Some(c) = r.read_chunk(len - buf.len()).await.map_err(std::io::Error::other)? else {
            return Err(std::io::Error::other("message cut off"));
        };
        buf.extend_from_slice(&c);
    }
    ciborium::from_reader(&buf[..]).map_err(std::io::Error::other)
}

/// `known`: whether the sender is a paired device. Strangers only get to send small messages.
pub async fn receive_request(r: &mut RecvStream, known: bool) -> std::io::Result<Envelope> {
    receive(r, if known { MAX_REQUEST } else { 4096 }).await
}

pub async fn receive_reply<T: DeserializeOwned>(r: &mut RecvStream) -> std::io::Result<T> {
    receive(r, MAX_REPLY).await
}
