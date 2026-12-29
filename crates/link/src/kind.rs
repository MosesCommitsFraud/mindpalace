//! What a file is, roughly, for the operator's overview at the gateway. The name of a file never leaves the devices,
//! and an ending can be part of a name ("Treffen.Klaus"): only endings from this list are told, everything else is
//! "other".

pub const OTHER: &str = "other";

/// Group and its endings.
const KINDS: [(&str, &[&str]); 9] = [
    ("image", &["jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff", "svg", "ico", "raw", "dng", "psd"]),
    ("video", &["mov", "mp4", "m4v", "avi", "mkv", "webm", "mpg", "mpeg", "3gp"]),
    ("audio", &["mp3", "m4a", "wav", "aac", "flac", "ogg", "opus", "aiff", "caf"]),
    ("document", &["pdf", "doc", "docx", "odt", "rtf", "pages", "epub", "eml", "msg"]),
    ("table", &["xls", "xlsx", "xlsm", "ods", "csv", "tsv", "numbers", "db", "sqlite", "parquet"]),
    ("slides", &["ppt", "pptx", "odp", "key"]),
    ("text", &["txt", "md", "log", "tex", "ics", "vcf"]),
    ("code", &["html", "htm", "css", "js", "ts", "json", "xml", "yaml", "yml", "toml", "ini", "py", "rs", "swift", "java", "kt", "c", "cpp", "h", "cs", "go", "rb", "php", "sh", "ps1", "sql", "ipynb"]),
    ("archive", &["zip", "7z", "rar", "tar", "gz", "tgz", "xz", "bz2", "dmg", "iso", "exe", "msi", "apk"]),
];

/// "Vertrag.PDF" → "pdf", "Treffen.Klaus" → "other".
pub fn of(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    KINDS.iter().flat_map(|(_, l)| l.iter()).find(|k| **k == ending).copied().unwrap_or(OTHER)
}

/// "pdf" → "document"; "other" for what is not in the list, "" when nothing is known.
pub fn group(kind: &str) -> &'static str {
    if kind.is_empty() {
        return "";
    }
    KINDS.iter().find(|(_, l)| l.contains(&kind)).map_or(OTHER, |(g, _)| g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_endings_are_told() {
        assert_eq!((of("Vertrag Müller.PDF"), of("Treffen.Klaus"), of("ohne"), of("a.tar.gz")), ("pdf", OTHER, OTHER, "gz"));
        assert_eq!((group("heic"), group("other"), group("later"), group("")), ("image", OTHER, OTHER, ""));
    }
}
