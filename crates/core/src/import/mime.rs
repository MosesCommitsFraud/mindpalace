//! Byte / charset helpers, HTML → text, .eml (MIME) and pasted text (port of electron/importParse.ts).

use super::{ImportedMessage, Source, clip};
use chrono::{DateTime, Local, NaiveDate, TimeZone, Utc};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

macro_rules! re {
    ($s:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| Regex::new($s).unwrap())
    }};
}

/// Bytes → "binary" string (one char per byte), so MIME structure can be parsed before charsets are decoded.
pub fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

fn binary_to_bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| (c as u32 & 0xff) as u8).collect()
}

pub fn decode_charset(bytes: &[u8], charset: Option<&str>) -> String {
    let mut cs = charset.unwrap_or("utf-8").trim().trim_matches('"').to_lowercase();
    if cs == "us-ascii" || cs == "ascii" {
        cs = "utf-8".into();
    }
    if cs == "iso-8859-1" || cs == "latin1" {
        cs = "windows-1252".into(); // superset, what mailers really mean
    }
    match encoding_rs::Encoding::for_label(cs.as_bytes()) {
        Some(enc) => enc.decode_without_bom_handling(bytes).0.into_owned(),
        None => String::from_utf8(bytes.to_vec()).unwrap_or_else(|_| latin1(bytes)),
    }
}

/// Quoted-printable → bytes (RFC 2045). `header` = RFC 2047 "Q" encoding (underscore = space).
pub fn decode_quoted_printable(input: &str, header: bool) -> Vec<u8> {
    let s: String = if header { input.replace('_', " ") } else { re!(r"=\r?\n").replace_all(input, "").into_owned() };
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'=' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'='));
            i += 3;
            continue;
        }
        // keep the char's low byte like JS charCodeAt & 0xff (the input is a binary string here)
        let ch = s[i..].chars().next().unwrap();
        out.push((ch as u32 & 0xff) as u8);
        i += ch.len_utf8();
    }
    out
}

/// Base64 → bytes; ignores whitespace and junk, tolerates missing padding.
pub fn decode_base64(input: &str) -> Vec<u8> {
    const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = vec![];
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in input.bytes() {
        let Some(v) = B64.iter().position(|&x| x == c) else { continue };
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    out
}

/// RFC 2047 encoded words ("=?utf-8?Q?Gr=C3=BC=C3=9Fe?="); whitespace between adjacent words is dropped.
pub fn decode_mime_words(s: &str) -> String {
    let word = r"=\?[^?]+\?[BbQq]\?[^?]*\?=";
    // drop whitespace between two adjacent encoded words (no look-ahead in `regex`: loop)
    let pair = re!(r"(=\?[^?]+\?[BbQq]\?[^?]*\?=)\s+(=\?[^?]+\?[BbQq]\?[^?]*\?=)");
    let mut joined = s.to_string();
    loop {
        let next = pair.replace(&joined, "$1$2").into_owned();
        if next == joined {
            break;
        }
        joined = next;
    }
    let _ = word;
    re!(r"=\?([^?*]+)(?:\*[^?]*)?\?([BbQq])\?([^?]*)\?=")
        .replace_all(&joined, |c: &regex::Captures| {
            let bytes = if c[2].eq_ignore_ascii_case("B") { decode_base64(&c[3]) } else { decode_quoted_printable(&c[3], true) };
            decode_charset(&bytes, Some(&c[1]))
        })
        .into_owned()
}

fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "nbsp" => " ",
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "auml" => "ä",
        "ouml" => "ö",
        "uuml" => "ü",
        "Auml" => "Ä",
        "Ouml" => "Ö",
        "Uuml" => "Ü",
        "szlig" => "ß",
        "euro" => "€",
        "ndash" => "–",
        "mdash" => "—",
        "hellip" => "…",
        "bdquo" => "„",
        "ldquo" => "“",
        "rdquo" => "”",
        "lsquo" => "‘",
        "rsquo" => "’",
        "sbquo" => "‚",
        "laquo" => "«",
        "raquo" => "»",
        "middot" => "·",
        "bull" => "•",
        "copy" => "©",
        "reg" => "®",
        "eacute" => "é",
        "egrave" => "è",
        "agrave" => "à",
        "shy" => "",
        _ => return None,
    })
}

pub fn decode_entities(s: &str) -> String {
    re!(r"(?i)&(#x[0-9a-f]+|#\d+|[a-z]+);")
        .replace_all(s, |c: &regex::Captures| {
            let e = &c[1];
            if let Some(num) = e.strip_prefix('#') {
                let n = if let Some(h) = num.strip_prefix(['x', 'X']) { u32::from_str_radix(h, 16).ok() } else { num.parse().ok() };
                return n.and_then(char::from_u32).map(String::from).unwrap_or_else(|| c[0].to_string());
            }
            entity(e).or_else(|| entity(&e.to_lowercase())).map(String::from).unwrap_or_else(|| c[0].to_string())
        })
        .into_owned()
}

pub fn html_to_text(html: &str) -> String {
    let mut s = re!(r"<!--[\s\S]*?-->").replace_all(html, "").into_owned();
    for tag in ["head", "style", "script", "title", "xml"] {
        let r = Regex::new(&format!(r"(?i)<{tag}\b[\s\S]*?</{tag}\s*>")).unwrap();
        s = r.replace_all(&s, "").into_owned();
    }
    s = re!(r"(?i)<br\s*/?>").replace_all(&s, "\n").into_owned();
    s = re!(r"(?i)<li\b[^>]*>").replace_all(&s, "\n- ").into_owned();
    s = re!(r"(?i)</(p|h[1-6])\s*>").replace_all(&s, "\n\n").into_owned();
    s = re!(r"(?i)</(div|tr|blockquote|table|ul|ol)\s*>").replace_all(&s, "\n").into_owned();
    s = re!(r"(?i)</t[dh]\s*>").replace_all(&s, "\t").into_owned();
    s = re!(r"<[^>]+>").replace_all(&s, "").into_owned();
    tidy(&decode_entities(&s))
}

/// Normalises whitespace: no trailing spaces, at most one empty line in a row.
pub fn tidy(s: &str) -> String {
    let s = s.replace("\r\n", "\n").replace('\r', "\n").replace('\u{a0}', " ");
    let lines: Vec<String> = s.split('\n').map(|l| re!(r"[ \t]+").replace_all(l, " ").trim_end().to_string()).collect();
    let joined = lines.join("\n");
    re!(r"\n{3,}").replace_all(&joined, "\n\n").trim().to_string()
}

/* ---------------- .eml ---------------- */

struct MimePart {
    headers: HashMap<String, String>,
    /// raw body as a binary string
    body: String,
}

fn split_part(raw: &str) -> MimePart {
    let (head, body) = match re!(r"\r?\n\r?\n").find(raw) {
        Some(m) => (&raw[..m.start()], &raw[m.end()..]),
        None => (raw, ""),
    };
    let unfolded = re!(r"\r?\n[ \t]+").replace_all(head, " ");
    let mut headers = HashMap::new();
    for line in unfolded.split('\n').map(|l| l.trim_end_matches('\r')) {
        let Some(i) = line.find(':') else { continue };
        if i == 0 {
            continue;
        }
        let k = line[..i].trim().to_lowercase();
        headers.entry(k).or_insert_with(|| line[i + 1..].trim().to_string());
    }
    MimePart { headers, body: body.to_string() }
}

fn header_param(value: Option<&String>, name: &str) -> Option<String> {
    let v = value?;
    let r = Regex::new(&format!(r#"(?i)(?:^|;)\s*{name}\s*=\s*(?:"([^"]*)"|([^;\s]+))"#)).ok()?;
    let c = r.captures(v)?;
    c.get(1).or_else(|| c.get(2)).map(|m| m.as_str().to_string())
}

fn decode_part_body(p: &MimePart) -> String {
    let enc = p.headers.get("content-transfer-encoding").map(|s| s.to_lowercase()).unwrap_or_default();
    let bytes = if enc.contains("base64") {
        decode_base64(&p.body)
    } else if enc.contains("quoted-printable") {
        decode_quoted_printable(&p.body, false)
    } else {
        binary_to_bytes(&p.body)
    };
    decode_charset(&bytes, header_param(p.headers.get("content-type"), "charset").as_deref())
}

#[derive(Default)]
struct Best {
    plain: Option<String>,
    html: Option<String>,
}

/// The best text of a MIME tree: text/plain first, else text/html converted. Attachments are skipped.
fn best_text(p: &MimePart, depth: u32) -> Best {
    let ct = p.headers.get("content-type").map(|s| s.to_lowercase()).unwrap_or_else(|| "text/plain".into());
    let disp = p.headers.get("content-disposition").map(|s| s.to_lowercase()).unwrap_or_default();
    if depth > 8 {
        return Best::default();
    }
    if ct.starts_with("multipart/") {
        let Some(boundary) = header_param(p.headers.get("content-type"), "boundary") else { return Best::default() };
        let b = regex::escape(&boundary);
        let close = Regex::new(&format!(r"(?:^|\r?\n)--{b}--")).unwrap();
        let inner = match close.find(&p.body) {
            Some(m) => &p.body[..m.start()],
            None => &p.body[..],
        };
        let sep = Regex::new(&format!(r"(?:^|\r?\n)--{b}[ \t]*\r?\n")).unwrap();
        let mut out = Best::default();
        for c in sep.split(inner).skip(1) {
            if c.trim().is_empty() {
                continue;
            }
            let sub = best_text(&split_part(c), depth + 1);
            if out.plain.is_none() {
                out.plain = sub.plain;
            }
            if out.html.is_none() {
                out.html = sub.html;
            }
        }
        return out;
    }
    if disp.starts_with("attachment") {
        return Best::default();
    }
    if ct.starts_with("text/html") {
        return Best { html: Some(decode_part_body(p)), ..Default::default() };
    }
    if ct.starts_with("text/plain") || !p.headers.contains_key("content-type") {
        return Best { plain: Some(decode_part_body(p)), ..Default::default() };
    }
    Best::default()
}

/// RFC 2822 / ISO dates → ISO 8601 UTC ("2026-12-04T13:03:00.000Z").
pub fn iso_date(v: Option<&str>) -> Option<String> {
    let v = re!(r"\s*\([^)]*\)\s*$").replace(v?.trim(), "").into_owned();
    if v.is_empty() {
        return None;
    }
    let dt = DateTime::parse_from_rfc2822(&v).or_else(|_| DateTime::parse_from_rfc3339(&v)).ok()?;
    Some(to_iso(dt.with_timezone(&Utc)))
}

pub fn to_iso(dt: DateTime<Utc>) -> String {
    dt.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn clean_address(v: &str) -> String {
    decode_mime_words(v).replace('"', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn parse_eml(bytes: &[u8]) -> Result<ImportedMessage, String> {
    let root = split_part(&latin1(bytes));
    if root.headers.is_empty() {
        return Err(tr!("Keine E-Mail-Kopfzeilen gefunden", "No email headers found").into());
    }
    let best = best_text(&root, 0);
    let body = match (&best.plain, &best.html) {
        (Some(p), _) if !p.trim().is_empty() => tidy(p),
        (_, Some(h)) => html_to_text(h),
        _ => String::new(),
    };
    Ok(ImportedMessage {
        source: Source::Mail,
        subject: decode_mime_words(root.headers.get("subject").map(String::as_str).unwrap_or("")).trim().to_string(),
        from: clean_address(root.headers.get("from").map(String::as_str).unwrap_or("")),
        date: iso_date(root.headers.get("date").map(String::as_str)),
        body: clip(&body),
        file_name: None,
    })
}

/* ---------------- pasted / dropped text ---------------- */

fn header_key(k: &str) -> Option<&'static str> {
    Some(match k {
        "von" | "from" => "from",
        "gesendet" | "sent" | "datum" | "date" => "date",
        "betreff" | "subject" => "subject",
        "an" | "to" | "cc" => "to",
        _ => return None,
    })
}

fn local_iso(y: i32, m: u32, d: u32, h: u32, min: u32) -> Option<String> {
    let nd = NaiveDate::from_ymd_opt(y, m, d)?.and_hms_opt(h, min, 0)?;
    Local.from_local_datetime(&nd).single().map(|t| to_iso(t.with_timezone(&Utc)))
}

/// German / English Outlook date lines ("Montag, 7. Dezember 2026 10:15") → ISO when parseable.
fn parse_loose_date(s: &str) -> Option<String> {
    if let Some(d) = iso_date(Some(s)) {
        return Some(d);
    }
    const MONTHS: [&str; 12] = ["januar", "februar", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "dezember"];
    if let Some(c) = re!(r"(\d{1,2})\.\s*([A-Za-zäÄ]+)\s+(\d{4})(?:\s+(\d{1,2}):(\d{2}))?").captures(s)
        && let Some(mi) = MONTHS.iter().position(|m| *m == c[2].to_lowercase())
    {
        let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok()).unwrap_or(0);
        return local_iso(c[3].parse().ok()?, mi as u32 + 1, n(1), n(4), n(5));
    }
    if let Some(c) = re!(r"(\d{1,2})\.(\d{1,2})\.(\d{4})(?:,?\s+(\d{1,2}):(\d{2}))?").captures(s) {
        let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok()).unwrap_or(0);
        return local_iso(c[3].parse().ok()?, n(2), n(1), n(4), n(5));
    }
    None
}

/// Pasted / dropped text (+ optional HTML) → a message. Recognises a single URL ("web"), Outlook headers at the
/// top ("outlook" with sender / date / subject) and Teams markup or "[10:32] Name" / "Name 10:32" first lines.
pub fn parse_text_import(text: &str, html: Option<&str>) -> Option<ImportedMessage> {
    let mut body = tidy(text);
    if body.is_empty()
        && let Some(h) = html
    {
        body = html_to_text(h);
    }
    if body.is_empty() {
        return None;
    }
    if re!(r"(?i)^https?://\S+$").is_match(&body) {
        return Some(ImportedMessage { source: Source::Web, subject: body.clone(), from: String::new(), date: None, body, file_name: None });
    }
    let lines: Vec<&str> = body.split('\n').collect();
    let mut head: HashMap<&str, String> = HashMap::new();
    let mut i = 0;
    while i < lines.len().min(12) {
        let line = lines[i].trim();
        let key = re!(r"^([A-Za-zäöü]+):\s*(.*)$").captures(line).and_then(|c| header_key(&c[1].to_lowercase()).map(|k| (k, c[2].trim().to_string())));
        match key {
            Some((k, v)) => {
                head.entry(k).or_insert(v);
            }
            None => {
                if line.is_empty() && !head.is_empty() {
                    i += 1;
                    continue;
                }
                if !head.is_empty() || i > 3 {
                    break;
                }
            }
        }
        i += 1;
    }
    if head.contains_key("from") && (head.contains_key("subject") || head.contains_key("date")) {
        return Some(ImportedMessage {
            source: Source::Outlook,
            subject: head.get("subject").cloned().unwrap_or_default(),
            from: head["from"].clone(),
            date: head.get("date").and_then(|d| parse_loose_date(d)),
            body: clip(&tidy(&lines[i.min(lines.len())..].join("\n"))),
            file_name: None,
        });
    }
    let teams_html = html.is_some_and(|h| re!(r#"(?i)schema\.skype\.com|teams\.microsoft\.com|data-tid=|itemprop="copy-paste-block"|class="?[^"]*\bfui-"#).is_match(h));
    let first = lines[0].trim();
    let bracket = re!(r"^\[(\d{1,2}[.:]\d{2}(?:\s*(?:AM|PM))?|[^\]]{3,30})\]\s+(.{2,60})$").captures(first);
    let trailing = re!(r"^(.{2,60}?)\s+(?:\d{1,2}\.\d{1,2}\.(?:\d{2,4})?\s+)?(\d{1,2}:\d{2})$").captures(first);
    let trailing_ok = trailing.is_some() && lines.len() > 1;
    if teams_html || bracket.is_some() || trailing_ok {
        let from = match (&bracket, &trailing) {
            (Some(b), _) => b[2].to_string(),
            (None, Some(t)) => t[1].to_string(),
            _ => String::new(),
        };
        let rest = if bracket.is_some() || trailing_ok { lines[1..].join("\n") } else { body.clone() };
        let rest = tidy(&rest);
        return Some(ImportedMessage { source: Source::Teams, subject: String::new(), from: from.trim().to_string(), date: None, body: clip(if rest.is_empty() { &body } else { &rest }), file_name: None });
    }
    Some(ImportedMessage { source: Source::Text, subject: String::new(), from: String::new(), date: None, body: clip(&body), file_name: None })
}
