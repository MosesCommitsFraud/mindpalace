//! Outlook .msg files: a minimal read-only Compound File Binary reader plus the MAPI properties a note needs
//! (port of the .msg part of electron/importParse.ts).

use super::mime::{decode_charset, html_to_text, iso_date, tidy, to_iso};
use super::{ImportedMessage, Source, clip};
use std::collections::{HashMap, HashSet};

pub const CFB_SIG: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const ENDOFCHAIN: u32 = 0xffff_fffe;
const FREESECT: u32 = 0xffff_ffff;
const NOSTREAM: u32 = 0xffff_ffff;

#[derive(Clone)]
struct DirEntry {
    name: String,
    /// 1 storage, 2 stream, 5 root
    kind: u8,
    left: u32,
    right: u32,
    child: u32,
    start: u32,
    size: u32,
}

pub struct CfbReader<'a> {
    bytes: &'a [u8],
    sector_size: usize,
    mini_sector_size: usize,
    mini_cutoff: u32,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    dir: Vec<DirEntry>,
    mini_stream: Vec<u8>,
}

fn rd16(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).unwrap_or(0)
}
fn rd32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).unwrap_or(0)
}

impl<'a> CfbReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self, String> {
        if bytes.len() < 512 || bytes[..8] != CFB_SIG {
            return Err(tr!("Keine Outlook-Nachricht (.msg)", "Not an Outlook message (.msg)").into());
        }
        let shift = rd16(bytes, 0x1e);
        let mini_shift = rd16(bytes, 0x20);
        if shift != 9 && shift != 12 {
            return Err(tr!("Unbekanntes .msg-Format", "Unknown .msg format").into());
        }
        let mut r = Self {
            bytes,
            sector_size: 1 << shift,
            mini_sector_size: 1 << if mini_shift == 0 { 6 } else { mini_shift },
            mini_cutoff: match rd32(bytes, 0x38) {
                0 => 4096,
                n => n,
            },
            fat: vec![],
            mini_fat: vec![],
            dir: vec![],
            mini_stream: vec![],
        };
        r.read_fat()?;
        r.read_dir()?;
        let root = r.dir.first().cloned().filter(|d| d.kind == 5).ok_or(tr!("Beschädigte .msg-Datei (kein Stammverzeichnis)", "Corrupted .msg file (no root directory)"))?;
        r.mini_stream = r.read_chain_fat(root.start, Some(root.size as usize))?;
        let mf = r.read_chain_fat(rd32(bytes, 0x3c), None)?;
        r.mini_fat = mf.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Ok(r)
    }

    fn sector(&self, n: u32) -> Result<&'a [u8], String> {
        let off = (n as usize + 1) * self.sector_size;
        if off >= self.bytes.len() {
            return Err(tr!("Beschädigte .msg-Datei (Sektor außerhalb)", "Corrupted .msg file (sector out of range)").into());
        }
        Ok(&self.bytes[off..(off + self.sector_size).min(self.bytes.len())])
    }

    fn read_fat(&mut self) -> Result<(), String> {
        let mut fat_sectors = vec![];
        for i in 0..109 {
            let s = rd32(self.bytes, 0x4c + i * 4);
            if s != FREESECT && s != ENDOFCHAIN {
                fat_sectors.push(s);
            }
        }
        let mut difat = rd32(self.bytes, 0x44);
        let per = self.sector_size / 4 - 1;
        let mut guard = 0;
        while difat != ENDOFCHAIN && difat != FREESECT && guard < 10_000 {
            let sec = self.sector(difat)?;
            for i in 0..per {
                let s = rd32(sec, i * 4);
                if s != FREESECT && s != ENDOFCHAIN {
                    fat_sectors.push(s);
                }
            }
            difat = rd32(sec, per * 4);
            guard += 1;
        }
        for s in fat_sectors {
            let sec = self.sector(s)?;
            self.fat.extend(sec.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])));
        }
        Ok(())
    }

    /// Follows a FAT chain; guards against loops and out-of-range links.
    fn chain(start: u32, table: &[u32]) -> Vec<u32> {
        let mut out = vec![];
        let mut seen = HashSet::new();
        let mut s = start;
        while (s as usize) < table.len() && seen.insert(s) {
            out.push(s);
            s = table[s as usize];
        }
        out
    }

    fn read_chain_fat(&self, start: u32, size: Option<usize>) -> Result<Vec<u8>, String> {
        if start == ENDOFCHAIN || start == FREESECT {
            return Ok(vec![]);
        }
        let mut out = vec![];
        for s in Self::chain(start, &self.fat) {
            let sec = self.sector(s)?;
            out.extend_from_slice(&sec[..self.sector_size.min(sec.len())]);
            // short last sector: pad like a Uint8Array of full sector size
            out.resize(out.len() + self.sector_size - self.sector_size.min(sec.len()), 0);
        }
        if let Some(n) = size {
            out.truncate(n);
        }
        Ok(out)
    }

    fn read_chain_mini(&self, start: u32, size: usize) -> Vec<u8> {
        if start == ENDOFCHAIN || start == FREESECT {
            return vec![];
        }
        let ms = self.mini_sector_size;
        let mut out = vec![];
        for n in Self::chain(start, &self.mini_fat) {
            let a = (n as usize * ms).min(self.mini_stream.len());
            let b = (a + ms).min(self.mini_stream.len());
            out.extend_from_slice(&self.mini_stream[a..b]);
            out.resize(out.len() + ms - (b - a), 0);
        }
        out.truncate(size);
        out
    }

    fn read_dir(&mut self) -> Result<(), String> {
        let data = self.read_chain_fat(rd32(self.bytes, 0x30), None)?;
        let mut o = 0;
        while o + 128 <= data.len() {
            let name_len = (rd16(&data, o + 64) as usize).min(64);
            let mut units = vec![];
            let mut i = 0;
            while i + 2 < name_len && i < 62 {
                let c = rd16(&data, o + i);
                if c == 0 {
                    break;
                }
                units.push(c);
                i += 2;
            }
            self.dir.push(DirEntry {
                name: String::from_utf16_lossy(&units),
                kind: data[o + 66],
                left: rd32(&data, o + 68),
                right: rd32(&data, o + 72),
                child: rd32(&data, o + 76),
                start: rd32(&data, o + 116),
                size: rd32(&data, o + 120),
            });
            o += 128;
        }
        Ok(())
    }

    /// Lower-cased names → entries of the direct children of the root storage.
    fn root_streams(&self) -> HashMap<String, DirEntry> {
        let mut out = HashMap::new();
        let mut stack = vec![self.dir.first().map(|d| d.child).unwrap_or(NOSTREAM)];
        let mut seen = HashSet::new();
        while let Some(i) = stack.pop() {
            if i == NOSTREAM || i as usize >= self.dir.len() || !seen.insert(i) {
                continue;
            }
            let e = &self.dir[i as usize];
            if e.kind == 2 {
                out.insert(e.name.to_lowercase(), e.clone());
            }
            stack.push(e.left);
            stack.push(e.right);
        }
        out
    }

    fn read(&self, e: &DirEntry) -> Result<Vec<u8>, String> {
        if e.size < self.mini_cutoff {
            return Ok(self.read_chain_mini(e.start, e.size as usize));
        }
        self.read_chain_fat(e.start, Some(e.size as usize))
    }
}

const PT_STRING8: u32 = 0x001e;
const PT_UNICODE: u32 = 0x001f;
const PT_BINARY: u32 = 0x0102;
const PT_SYSTIME: u32 = 0x0040;

fn utf16le(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

fn filetime_to_iso(lo: u32, hi: u32) -> Option<String> {
    let ms = ((hi as f64) * 4294967296.0 + lo as f64) / 10000.0 - 11644473600000.0;
    if ms > 0.0 && ms < 4102444800000.0 { chrono::DateTime::from_timestamp_millis(ms as i64).map(to_iso) } else { None }
}

pub fn parse_msg(bytes: &[u8]) -> Result<ImportedMessage, String> {
    let cfb = CfbReader::new(bytes)?;
    let streams = cfb.root_streams();
    let prop = |id: u32, types: &[u32]| -> Option<(u32, Vec<u8>)> {
        for &t in types {
            let name = format!("__substg1.0_{id:04x}{t:04x}");
            if let Some(e) = streams.get(&name) {
                return cfb.read(e).ok().map(|d| (t, d));
            }
        }
        None
    };
    let text = |id: u32| -> String {
        match prop(id, &[PT_UNICODE, PT_STRING8]) {
            None => String::new(),
            Some((t, d)) => {
                let s = if t == PT_UNICODE { utf16le(&d) } else { decode_charset(&d, Some("windows-1252")) };
                s.trim_end_matches('\0').to_string()
            }
        }
    };
    let subject = Some(text(0x0037)).filter(|s| !s.is_empty()).unwrap_or_else(|| text(0x0e1d));
    let from_name = Some(text(0x0c1a)).filter(|s| !s.is_empty()).unwrap_or_else(|| text(0x0042));
    let from_mail = Some(text(0x0c1f)).filter(|s| !s.is_empty()).unwrap_or_else(|| text(0x0065));
    let mut body = text(0x1000);
    if body.trim().is_empty()
        && let Some((t, d)) = prop(0x1013, &[PT_BINARY, PT_UNICODE, PT_STRING8])
    {
        body = html_to_text(&if t == PT_UNICODE { utf16le(&d) } else { decode_charset(&d, Some("utf-8")) });
    }
    // fixed-size properties (PT_SYSTIME) live in __properties_version1.0: 32 byte header, then 16 byte records
    let mut date = None;
    if let Some(e) = streams.get("__properties_version1.0")
        && let Ok(data) = cfb.read(e)
    {
        let mut found: HashMap<u32, Option<String>> = HashMap::new();
        let mut o = 32;
        while o + 16 <= data.len() {
            let tag = rd32(&data, o);
            if tag & 0xffff == PT_SYSTIME {
                found.insert(tag >> 16, filetime_to_iso(rd32(&data, o + 8), rd32(&data, o + 12)));
            }
            o += 16;
        }
        date = found.get(&0x0039).cloned().flatten().or_else(|| found.get(&0x0e06).cloned().flatten());
    }
    if date.is_none() {
        let headers = text(0x007d);
        date = headers.lines().find_map(|l| l.strip_prefix("Date:").or_else(|| l.strip_prefix("date:"))).and_then(|v| iso_date(Some(v.trim())));
    }
    if subject.is_empty() && body.trim().is_empty() {
        return Err(tr!("Keine Nachricht in der .msg-Datei gefunden", "No message found in the .msg file").into());
    }
    let from = if !from_name.is_empty() && !from_mail.is_empty() && from_name != from_mail && from_mail.contains('@') {
        format!("{from_name} <{from_mail}>")
    } else if !from_name.is_empty() {
        from_name
    } else {
        from_mail
    };
    Ok(ImportedMessage { source: Source::Outlook, subject: subject.trim().to_string(), from, date, body: clip(&tidy(&body)), file_name: None })
}
