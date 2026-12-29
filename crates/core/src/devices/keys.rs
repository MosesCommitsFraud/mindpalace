//! Where the keys of a paired PC live: encrypted with the Windows account, outside the data folder.

use crate::storage::write_atomic;
use std::path::PathBuf;

pub trait Secrets: Send + Sync {
    fn read(&self, name: &str) -> Option<Vec<u8>>;
    /// None deletes. False when it could not be stored.
    fn write(&self, name: &str, value: Option<&[u8]>) -> bool;
}

/// One file per key. Only the same Windows user can open it (DPAPI).
pub struct UserKeys(pub PathBuf);

impl Secrets for UserKeys {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        protect::open(&std::fs::read(self.0.join(format!("{name}.key"))).ok()?)
    }

    fn write(&self, name: &str, value: Option<&[u8]>) -> bool {
        let file = self.0.join(format!("{name}.key"));
        match value {
            None => std::fs::remove_file(&file).is_ok() || !file.exists(),
            Some(v) => protect::seal(v).is_some_and(|sealed| std::fs::create_dir_all(&self.0).is_ok() && write_atomic(&file, &sealed).is_ok()),
        }
    }
}

#[cfg(windows)]
mod protect {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
    use windows::core::PCWSTR;

    fn blob(b: &[u8]) -> Option<CRYPT_INTEGER_BLOB> {
        Some(CRYPT_INTEGER_BLOB { cbData: b.len().try_into().ok()?, pbData: b.as_ptr().cast_mut() })
    }

    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: Windows filled `out` with a buffer of this length, which is ours to free
        unsafe {
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(out.pbData.cast())));
            v
        }
    }

    pub fn seal(plain: &[u8]) -> Option<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: the input is only read, and `plain` outlives the call
        unsafe { CryptProtectData(&blob(plain)?, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.ok()?;
        Some(take(out))
    }

    pub fn open(sealed: &[u8]) -> Option<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: as above
        unsafe { CryptUnprotectData(&blob(sealed)?, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.ok()?;
        Some(take(out))
    }
}

/// The PC app is for Windows; elsewhere nothing is stored rather than stored unprotected.
#[cfg(not(windows))]
mod protect {
    pub fn seal(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
    pub fn open(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn keys_are_stored_encrypted() {
        let dir = std::env::temp_dir().join(format!("mp-keys-{}", std::process::id()));
        let k = UserKeys(dir.clone());
        assert!(k.read("palace").is_none());
        assert!(k.write("palace", Some(b"sehr geheimer Schluessel")));
        let raw = std::fs::read(dir.join("palace.key")).unwrap();
        assert!(!raw.windows(8).any(|w| w == b"geheimer"));
        assert_eq!(k.read("palace").as_deref(), Some(&b"sehr geheimer Schluessel"[..]));
        assert!(k.write("palace", None) && k.write("palace", None) && k.read("palace").is_none());
        std::fs::remove_dir_all(dir).ok();
    }
}
