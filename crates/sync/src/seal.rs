//! Encryption of everything that leaves the device for the gateway: XChaCha20-Poly1305, a fresh random nonce for
//! every message. The gateway never gets the key.

use crate::replica::Change;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use std::io::{Read, Write};
use zeroize::ZeroizeOnDrop;

const NONCE: usize = 24;
/// Upper limit after unpacking, against a message that expands without end.
const MAX_PLAIN: u64 = 256 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq, ZeroizeOnDrop)]
pub struct PalaceKey([u8; 32]);

impl std::fmt::Debug for PalaceKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PalaceKey(…)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Changes,
    Snapshot,
}

impl Kind {
    fn label(self) -> &'static [u8] {
        match self {
            Kind::Changes => b"mindpalace/changes/1",
            Kind::Snapshot => b"mindpalace/snapshot/1",
        }
    }
}

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Crockford's base32: no I, L, O or U, so it can be read out and typed.
pub fn to_text(bytes: &[u8]) -> String {
    let (mut buf, mut bits, mut out) = (0u32, 0, String::new());
    for b in bytes {
        buf = (buf << 8) | *b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[(buf >> bits) as usize & 31] as char);
        }
        buf &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(ALPHABET[(buf << (5 - bits)) as usize & 31] as char);
    }
    out
}

/// The bytes of a base32 text; spaces and dashes are ignored, look-alikes accepted.
pub fn from_text(text: &str) -> Option<Vec<u8>> {
    let (mut buf, mut bits, mut out) = (0u32, 0, vec![]);
    for c in text.chars().filter(|c| !c.is_whitespace() && *c != '-') {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let v = ALPHABET.iter().position(|a| *a as char == c)? as u32;
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    (buf == 0).then_some(out)
}

fn part_label(file: &str, part: u32, parts: u32) -> Vec<u8> {
    format!("mindpalace/file/1/{file}/{part}/{parts}").into_bytes()
}

fn checksum(bytes: &[u8]) -> [u8; 2] {
    let sum = mindpalace_palace::model::stable_id(&[&to_text(bytes)]);
    [sum.as_bytes()[0], sum.as_bytes()[1]]
}

impl PalaceKey {
    pub fn generate() -> Self {
        let mut k = [0; 32];
        getrandom::fill(&mut k).expect("the system has no randomness");
        Self(k)
    }

    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        Some(Self(b.try_into().ok()?))
    }

    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The recovery key to write down, in groups of five.
    pub fn recovery_text(&self) -> String {
        let mut b = self.0.to_vec();
        b.extend(checksum(&self.0));
        let t = to_text(&b);
        t.as_bytes().chunks(5).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("-")
    }

    /// None when something was mistyped.
    pub fn from_recovery_text(text: &str) -> Option<Self> {
        let b = from_text(text)?;
        let (key, sum) = b.split_at_checked(32)?;
        (sum == checksum(key)).then(|| Self::from_bytes(key))?
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(Key::from_slice(&self.0))
    }

    /// Encrypts one piece of a file. It opens only as this piece of this file, so nobody can swap or shorten it.
    pub fn seal_part(&self, file: &str, part: u32, parts: u32, plain: &[u8]) -> Vec<u8> {
        let mut out = vec![0; NONCE];
        getrandom::fill(&mut out).expect("the system has no randomness");
        let aad = part_label(file, part, parts);
        let ct = self.cipher().encrypt(XNonce::from_slice(&out), Payload { msg: plain, aad: &aad }).expect("message too large to encrypt");
        out.extend(ct);
        out
    }

    pub fn open_part(&self, file: &str, part: u32, parts: u32, sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, ct) = sealed.split_at_checked(NONCE)?;
        self.cipher().decrypt(XNonce::from_slice(nonce), Payload { msg: ct, aad: &part_label(file, part, parts) }).ok()
    }

    pub fn seal(&self, kind: Kind, changes: &[Change]) -> Vec<u8> {
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        z.write_all(&serde_json::to_vec(changes).expect("changes are plain JSON")).expect("writing to memory");
        let plain = z.finish().expect("writing to memory");
        let mut out = vec![0; NONCE];
        getrandom::fill(&mut out).expect("the system has no randomness");
        let ct = self.cipher().encrypt(XNonce::from_slice(&out), Payload { msg: &plain, aad: kind.label() }).expect("message too large to encrypt");
        out.extend(ct);
        out
    }

    /// None when the key does not fit or the message was changed on its way.
    pub fn open(&self, kind: Kind, sealed: &[u8]) -> Option<Vec<Change>> {
        let (nonce, ct) = sealed.split_at_checked(NONCE)?;
        let plain = self.cipher().decrypt(XNonce::from_slice(nonce), Payload { msg: ct, aad: kind.label() }).ok()?;
        let mut json = vec![];
        flate2::read::ZlibDecoder::new(&plain[..]).take(MAX_PLAIN).read_to_end(&mut json).ok()?;
        serde_json::from_slice(&json).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replica::Stamp;

    #[test]
    fn only_the_right_key_opens_an_untouched_message() {
        let (a, b) = (PalaceKey::generate(), PalaceKey::generate());
        let c = vec![Change { rec: "e/1".into(), field: "title".into(), value: "Geheim".into(), at: Stamp(1, 0, "a".into()), seen: None }];
        let mut s = a.seal(Kind::Changes, &c);
        assert!(!s.windows(6).any(|w| w == b"Geheim"));
        assert_ne!(s, a.seal(Kind::Changes, &c));
        assert_eq!(a.open(Kind::Changes, &s).unwrap(), c);
        assert!(b.open(Kind::Changes, &s).is_none());
        assert!(a.open(Kind::Snapshot, &s).is_none());
        *s.last_mut().unwrap() ^= 1;
        assert!(a.open(Kind::Changes, &s).is_none());
        assert!(a.open(Kind::Changes, b"short").is_none());
    }

    #[test]
    fn recovery_key_survives_being_typed() {
        let k = PalaceKey::generate();
        let t = k.recovery_text();
        assert_eq!(PalaceKey::from_recovery_text(&t.to_lowercase().replace('-', " ")).unwrap(), k);
        let wrong = if t.starts_with('0') { t.replacen('0', "1", 1) } else { t.replacen(t.chars().next().unwrap(), "0", 1) };
        assert!(PalaceKey::from_recovery_text(&wrong).is_none());
        assert!(PalaceKey::from_recovery_text("ABC").is_none());
    }

    #[test]
    fn base32_round_trip() {
        for n in 0..40u8 {
            let b: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37)).collect();
            assert_eq!(from_text(&to_text(&b)).unwrap(), b);
        }
    }
}
