//! The code a new device reads: as a QR code or as text.

use crate::net::Gateway;
use mindpalace_sync::PalaceKey;
use mindpalace_sync::seal::{from_text, to_text};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const PREFIX: &str = "MP1-";

#[derive(Debug, Clone, PartialEq)]
pub struct Ticket {
    pub gateway: Gateway,
    /// Valid once and only for a short time.
    pub code: String,
    /// Only in the code of a paired device; an operator's invitation has none.
    pub key: Option<PalaceKey>,
}

#[derive(Serialize, Deserialize)]
struct Wire {
    g: Gateway,
    c: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    k: Option<serde_bytes::ByteBuf>,
}

fn sum(b: &[u8]) -> [u8; 3] {
    let h = Sha256::digest(b);
    [h[0], h[1], h[2]]
}

/// The name of a palace at the gateway. It follows from the key without giving it away, so that a device that
/// only has the recovery key finds its palace again.
pub fn palace_id(key: &PalaceKey) -> String {
    let mut h = Sha256::new();
    h.update(b"mindpalace/palace-id/1");
    h.update(key.bytes());
    to_text(&h.finalize()[..16])
}

impl Ticket {
    pub fn to_text(&self) -> String {
        let w = Wire { g: self.gateway.clone(), c: self.code.clone(), k: self.key.as_ref().map(|k| serde_bytes::ByteBuf::from(k.bytes().to_vec())) };
        let mut b = vec![];
        ciborium::into_writer(&w, &mut b).expect("writing to memory");
        b.extend(sum(&b));
        format!("{PREFIX}{}", to_text(&b))
    }

    /// Finds the code in a pasted text; None when it is incomplete or something else.
    pub fn parse(text: &str) -> Option<Self> {
        let t = text.trim();
        let start = t.to_ascii_uppercase().find(PREFIX)? + PREFIX.len();
        let b = from_text(t.get(start..)?)?;
        let (body, s) = b.split_at_checked(b.len().checked_sub(3)?)?;
        if s != sum(body) {
            return None;
        }
        let w: Wire = ciborium::from_reader(body).ok()?;
        w.g.addr()?;
        let key = match w.k {
            Some(k) => Some(PalaceKey::from_bytes(&k)?),
            None => None,
        };
        Some(Self { gateway: w.g, code: w.c, key })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{Reach, device_id};

    #[test]
    fn code_survives_copying_but_not_typos() {
        let t = Ticket {
            gateway: Gateway { id: device_id(&[7; 32]), reach: Reach::Public, relay: Some("https://relay.example/".into()), addrs: vec!["192.0.2.4:4242".into()] },
            code: "ABCDEF".into(),
            key: Some(PalaceKey::generate()),
        };
        let text = t.to_text();
        assert_eq!(Ticket::parse(&format!("  {}\n", text.to_lowercase())).unwrap(), t);
        let broken = text[..text.len() - 9].to_string() + "0" + &text[text.len() - 8..];
        assert!(broken == text || Ticket::parse(&broken).is_none());
        assert!(Ticket::parse(&text[..text.len() - 4]).is_none());
        assert!(Ticket::parse("MP1-").is_none());
        assert!(Ticket::parse("hallo").is_none());
        assert_ne!(palace_id(&PalaceKey::generate()), palace_id(&PalaceKey::generate()));
    }
}
