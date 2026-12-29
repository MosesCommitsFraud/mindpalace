//! The interface language, German or English. Both texts stand next to each other where they are used:
//! `tr!("Öffnen", "Open")` for a fixed text, `trf!("{n} offen", "{n} open")` instead of `format!`. So a missing
//! translation does not compile, and there are no keys to look up.
//!
//! The language is one value for the whole process (`set_lang`); texts follow with the next render.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    De,
    En,
}

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 { Lang::En } else { Lang::De }
}

pub fn is_en() -> bool {
    lang() == Lang::En
}

pub fn set_lang(l: Lang) {
    LANG.store((l == Lang::En) as u8, Ordering::Relaxed);
}

impl Lang {
    /// "de" / "en"; anything else (the setting "system") is None.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "de" => Some(Lang::De),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::De => "de",
            Lang::En => "en",
        }
    }

    /// The language's own name.
    pub fn name(self) -> &'static str {
        match self {
            Lang::De => "Deutsch",
            Lang::En => "English",
        }
    }

    /// German on a German Windows, otherwise English.
    pub fn system() -> Self {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            const LANG_GERMAN: u16 = 0x07;
            // SAFETY: takes nothing, only returns a number
            if unsafe { GetUserDefaultUILanguage() } & 0x3ff == LANG_GERMAN { Lang::De } else { Lang::En }
        }
        #[cfg(not(windows))]
        {
            if std::env::var("LANG").is_ok_and(|l| l.starts_with("de")) { Lang::De } else { Lang::En }
        }
    }
}

/// A number written with "." as its decimal point, in the language's notation ("1.5" / "1,5").
pub fn decimal(n: impl ToString) -> String {
    let s = n.to_string();
    if is_en() { s } else { s.replace('.', ",") }
}

/// The German or the English text, by the current language.
#[macro_export]
macro_rules! tr {
    ($de:expr, $en:expr $(,)?) => {
        if $crate::i18n::is_en() { $en } else { $de }
    };
}

/// `format!` with a German and an English pattern; the arguments are shared (or captured: `{n}`).
#[macro_export]
macro_rules! trf {
    ($de:literal, $en:literal $(, $($arg:tt)*)?) => {
        if $crate::i18n::is_en() { format!($en $(, $($arg)*)?) } else { format!($de $(, $($arg)*)?) }
    };
}
