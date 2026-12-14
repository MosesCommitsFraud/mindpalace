//! Minimal ZIP reader for backup imports (port of electron/zip.ts): the Gedankenbuch artifact saves
//! "Gedankenbuch <date>.zip" (stored, gedankenbuch.json + Markdown files); Mindpalace's own backup ZIP holds
//! mindpalace.json.

use std::io::Read;

pub struct ZipEntry {
    pub name: String,
    pub data: Vec<u8>,
}

fn u16_at(b: &[u8], o: usize) -> Result<usize, String> {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize).ok_or_else(|| tr!("ZIP-Verzeichnis ist beschädigt.", "The ZIP file is corrupted.").to_string())
}
fn u32_at(b: &[u8], o: usize) -> Result<u32, String> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| tr!("ZIP-Verzeichnis ist beschädigt.", "The ZIP file is corrupted.").to_string())
}

pub fn is_zip(b: &[u8]) -> bool {
    b.len() >= 4 && b[..4] == [0x50, 0x4b, 0x03, 0x04]
}

/// All file entries of a ZIP archive (stored or deflated); other methods (e.g. encrypted) are skipped.
pub fn read_zip(buf: &[u8]) -> Result<Vec<ZipEntry>, String> {
    // end of central directory: scan backwards (a comment of up to 64 KiB may follow it)
    let mut eocd = None;
    if buf.len() >= 22 {
        let lowest = (buf.len() - 22).saturating_sub(0xffff);
        for i in (lowest..=buf.len() - 22).rev() {
            if u32_at(buf, i)? == 0x0605_4b50 {
                eocd = Some(i);
                break;
            }
        }
    }
    let eocd = eocd.ok_or(tr!("Keine gültige ZIP-Datei.", "Not a valid ZIP file."))?;
    let count = u16_at(buf, eocd + 10)?;
    let mut p = u32_at(buf, eocd + 16)? as usize;
    let mut out = vec![];
    for _ in 0..count {
        if u32_at(buf, p)? != 0x0201_4b50 {
            return Err(tr!("ZIP-Verzeichnis ist beschädigt.", "The ZIP file is corrupted.").into());
        }
        let method = u16_at(buf, p + 10)?;
        let csize = u32_at(buf, p + 20)? as usize;
        let name_len = u16_at(buf, p + 28)?;
        let extra_len = u16_at(buf, p + 30)?;
        let comment_len = u16_at(buf, p + 32)?;
        let local = u32_at(buf, p + 42)? as usize;
        let name = String::from_utf8_lossy(buf.get(p + 46..p + 46 + name_len).ok_or(tr!("ZIP-Verzeichnis ist beschädigt.", "The ZIP file is corrupted."))?).into_owned();
        p += 46 + name_len + extra_len + comment_len;
        if name.ends_with('/') {
            continue;
        }
        if u32_at(buf, local)? != 0x0403_4b50 {
            return Err(tr!("ZIP-Eintrag ist beschädigt.", "The ZIP file is corrupted.").into());
        }
        let start = local + 30 + u16_at(buf, local + 26)? + u16_at(buf, local + 28)?;
        let raw = buf.get(start..start + csize).ok_or(tr!("ZIP-Eintrag ist beschädigt.", "The ZIP file is corrupted."))?;
        match method {
            0 => out.push(ZipEntry { name, data: raw.to_vec() }),
            8 => {
                let mut data = vec![];
                flate2::read::DeflateDecoder::new(raw).read_to_end(&mut data).map_err(|e| trf!("ZIP-Eintrag ist beschädigt: {e}", "The ZIP file is corrupted: {e}"))?;
                out.push(ZipEntry { name, data });
            }
            _ => {}
        }
    }
    Ok(out)
}

/// The data file of a backup ZIP: mindpalace.json, gedankenbuch.json, else the only .json.
pub fn backup_json_from_zip(buf: &[u8]) -> Result<Option<String>, String> {
    let entries: Vec<ZipEntry> = read_zip(buf)?.into_iter().filter(|e| e.name.to_lowercase().ends_with(".json")).collect();
    let base = |e: &ZipEntry| e.name.rsplit('/').next().unwrap_or("").to_lowercase();
    let pick = entries
        .iter()
        .find(|e| base(e) == "mindpalace.json")
        .or_else(|| entries.iter().find(|e| base(e) == "gedankenbuch.json"))
        .or_else(|| if entries.len() == 1 { entries.first() } else { None });
    Ok(pick.map(|e| String::from_utf8_lossy(&e.data).trim_start_matches('\u{feff}').to_string()))
}
