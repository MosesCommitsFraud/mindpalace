//! dictationText.ts: hold-key specs and inserting a transcript at the caret.

/// A hold-to-talk key ("Ctrl+Space", "F8", "Ctrl+Shift+D").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeySpec {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
    /// GPUI key name: "space", "f8", "d", "5".
    pub key: &'static str,
}

const KEYS: [&str; 36] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
];
const FKEYS: [&str; 24] = [
    "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12", "f13", "f14", "f15", "f16", "f17", "f18", "f19", "f20", "f21", "f22", "f23", "f24",
];

/// "Ctrl+Space" / "Ctrl+Shift+Space" / "F8" → KeySpec; "" or garbage → None.
pub fn parse_key_spec(s: &str) -> Option<KeySpec> {
    if s.trim().is_empty() {
        return None;
    }
    let mut spec = KeySpec::default();
    for raw in s.split('+') {
        let p = raw.trim().to_lowercase();
        match p.as_str() {
            "ctrl" | "control" | "strg" => spec.ctrl = true,
            "alt" => spec.alt = true,
            "shift" | "umschalt" => spec.shift = true,
            "meta" | "win" | "cmd" => spec.meta = true,
            "space" | "leertaste" => spec.key = "space",
            k => {
                let k = k.strip_prefix("key").or_else(|| k.strip_prefix("digit")).unwrap_or(k);
                spec.key = KEYS.iter().chain(FKEYS.iter()).find(|x| **x == k)?;
            }
        }
    }
    (!spec.key.is_empty()).then_some(spec)
}

impl KeySpec {
    /// A key-down with exactly these modifiers.
    pub fn matches(&self, key: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) -> bool {
        key == self.key && ctrl == self.ctrl && alt == self.alt && shift == self.shift && meta == self.meta
    }
}

/// Collapses whitespace (dictation.ts cleanText).
pub fn clean_text(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Inserts dictated text at the selection (byte offsets), with sensible spaces: a space before when the caret
/// follows a word, a space after when a word follows. Returns the new value and the caret after the text.
pub fn insert_transcript(value: &str, sel_start: usize, sel_end: usize, text: &str) -> (String, usize) {
    let t = text.trim();
    let clamp = |i: usize| {
        let mut i = i.min(value.len());
        while !value.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    if t.is_empty() {
        return (value.to_string(), clamp(sel_end));
    }
    let start = clamp(sel_start);
    let end = clamp(sel_end).max(start);
    let (before, after) = (&value[..start], &value[end..]);
    let lead = if !before.is_empty() && !before.ends_with(char::is_whitespace) { " " } else { "" };
    let trail = if !after.is_empty() && !after.starts_with(|c: char| c.is_whitespace() || ".,;:!?)".contains(c)) { " " } else { "" };
    let caret = before.len() + lead.len() + t.len();
    (format!("{before}{lead}{t}{trail}{after}"), caret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_specs() {
        let s = parse_key_spec("Ctrl+Space").unwrap();
        assert!(s.ctrl && s.key == "space" && !s.shift);
        assert_eq!(parse_key_spec("F8").unwrap().key, "f8");
        assert_eq!(parse_key_spec("Strg+Umschalt+D").unwrap(), KeySpec { ctrl: true, shift: true, key: "d", ..Default::default() });
        assert!(parse_key_spec("").is_none());
        assert!(parse_key_spec("Ctrl+Banane").is_none());
        assert!(s.matches("space", true, false, false, false));
        assert!(!s.matches("space", true, false, true, false));
    }

    #[test]
    fn inserts_with_spaces() {
        assert_eq!(insert_transcript("", 0, 0, " Hallo "), ("Hallo".into(), 5));
        assert_eq!(insert_transcript("Ein", 3, 3, "Test"), ("Ein Test".into(), 8));
        assert_eq!(insert_transcript("Ein .", 3, 3, "Test"), ("Ein Test .".into(), 8));
        assert_eq!(insert_transcript("AB", 1, 1, "x"), ("A x B".into(), 3));
        assert_eq!(insert_transcript("Ab, cd", 2, 2, "x"), ("Ab x, cd".into(), 4));
        assert_eq!(insert_transcript("Grüße", 2, 2, "x"), ("Gr x üße".into(), 4));
        assert_eq!(clean_text("  a \n b  "), "a b");
    }
}
