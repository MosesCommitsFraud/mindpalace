//! The search field of the settings navigation (SettingsDialog.tsx "Suchen"). Electron filters the
//! tabs by name; here it also finds settings rows across all tabs and jumps to them: the tab opens,
//! the section scrolls to the top and its card lights up briefly.

use crate::settings_view::SettingsTab;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::{Cell, RefCell};

/// German and English text.
type Text = (&'static str, &'static str);

/// One searchable settings row.
pub struct Hit {
    pub tab: SettingsTab,
    /// Section title as passed to `settings_view::section` (the jump target); "" = top of the page.
    section: Text,
    title: Text,
    /// Extra words the row is found by, of both languages.
    pub keys: &'static str,
    /// Providers page: which provider to select.
    pub provider: Option<&'static str>,
}

const fn hit(tab: SettingsTab, section: Text, title: Text, keys: &'static str) -> Hit {
    Hit { tab, section, title, keys, provider: None }
}

const fn prov(provider: &'static str, title: Text, keys: &'static str) -> Hit {
    Hit { tab: SettingsTab::Providers, section: ("", ""), title, keys, provider: Some(provider) }
}

impl Hit {
    pub fn section(&self) -> &'static str {
        tr!(self.section.0, self.section.1)
    }

    pub fn title(&self) -> &'static str {
        tr!(self.title.0, self.title.1)
    }
}

use SettingsTab::*;

pub const INDEX: &[Hit] = &[
    hit(General, ("KI", "AI"), ("Anbieter", "Provider"), "ki provider claude codex lokal aktiv local active"),
    hit(General, ("KI", "AI"), ("Modell", "Model"), "ki haiku sonnet opus gpt automatisch automatic"),
    hit(General, ("KI", "AI"), ("Ausweichen auf", "Fall back to"), "fallback ersatz fehler backup error"),
    hit(General, ("KI", "AI"), ("Ausweichmodell", "Fallback model"), "fallback modell"),
    hit(General, ("Speicherort", "Storage"), ("Datenordner", "Data folder"), "ordner pfad speicher daten sicherung backup folder path storage location data"),
    hit(General, ("Speicherort", "Storage"), ("Markdown-Kopie", "Markdown copy"), "markdown md spiegel export datei mirror file"),
    hit(Appearance, ("Sprache", "Language"), ("Sprache", "Language"), "sprache language deutsch englisch german english"),
    hit(Appearance, ("Oberfläche", "Interface"), ("Schrift und Abstände", "Text and spacing"), "größe schriftgröße zoom kompakt skalierung size font scale compact"),
    hit(Appearance, ("Oberfläche", "Interface"), ("Punktmatrix-Stil", "Dot matrix style"), "punkte punktmatrix dot matrix stil look led hex dots style"),
    hit(Appearance, ("", ""), ("Farbschema", "Color scheme"), "theme hell dunkel modus farbe system light dark mode colour appearance"),
    prov("claude", ("Claude Code", "Claude Code"), "anthropic anmeldung status programm sign in account program"),
    prov("codex", ("Codex", "Codex"), "openai anmeldung status programm sign in account program"),
    prov("codex", ("CODEX_HOME-Pfad", "CODEX_HOME path"), "codex home verzeichnis directory"),
    prov("claude", ("Programmpfad", "Program path"), "pfad cli binary installieren update install executable"),
    prov("claude", ("Denkaufwand", "Reasoning effort"), "thinking effort reasoning"),
    prov("claude", ("Modelle", "Models"), "modelle ausblenden liste hide list"),
    prov("local", ("Lokales Modell", "Local model"), "server openai kompatibel vllm ollama lm studio"),
    prov("local", ("Server-URL", "Server URL"), "adresse url lokal address local"),
    prov("local", ("API-Schlüssel", "API key"), "key token lokal local"),
    prov("local", ("Anzeigename", "Display name"), "name lokal local"),
    prov("local", ("Icon", "Icon"), "symbol bild lokal image local"),
    hit(Usage, ("", ""), ("Kosten", "Cost"), "nutzung dollar preis api schätzung price spend estimate"),
    hit(Usage, ("", ""), ("Tokens", "Tokens"), "nutzung verbrauch verlauf consumption history"),
    hit(Usage, ("", ""), ("Limits", "Limits"), "nutzung abo kontingent rate limit subscription allowance quota"),
    hit(Dictation, ("Diktieren", "Dictation"), ("Spracherkennung", "Speech recognition"), "diktieren sprache transkription whisper dictate voice transcription"),
    hit(Dictation, ("Diktieren", "Dictation"), ("Sprache", "Language"), "deutsch englisch automatisch german english automatic dictation"),
    hit(Dictation, ("Server", "Server"), ("Adresse", "Address"), "server url transkription transcription"),
    hit(Dictation, ("Server", "Server"), ("Verbindung testen", "Test connection"), "server test"),
    hit(Dictation, ("Modelle", "Models"), ("Sprachmodelle", "Speech models"), "whisper modell herunterladen lokal download local voice"),
    hit(Dictation, ("Bedienung", "Controls"), ("Taste zum Sprechen", "Push-to-talk key"), "hotkey tastenkürzel push to talk shortcut"),
    hit(Dictation, ("Bedienung", "Controls"), ("Nach dem Diktieren automatisch ausformulieren", "Write up automatically after dictation"), "ausformulieren automatisch formulate automatic"),
    hit(Dictation, ("Bedienung", "Controls"), ("Schnellerfassung", "Quick capture"), "quick capture hotkey"),
    hit(Notifications, ("Erinnerungen", "Reminders"), ("Benachrichtigungen", "Notifications"), "windows toast erinnerung reminder"),
    hit(Notifications, ("Erinnerungen", "Reminders"), ("Standard-Erinnerung", "Default reminder"), "fälligkeit uhrzeit erinnerung due time"),
    hit(Notifications, ("Erinnerungen", "Reminders"), ("Test-Benachrichtigung", "Test notification"), "testen try"),
    hit(Notifications, ("Später-Optionen", "Snooze options"), ("Später-Optionen", "Snooze options"), "snooze schlummern later"),
    hit(Notifications, ("Geplant", "Scheduled"), ("Geplante Erinnerungen", "Scheduled reminders"), "liste list upcoming"),
    hit(Devices, ("Koppeln", "Pairing"), ("Team-Code eingeben", "Enter team code"), "code einladung koppeln verbinden iphone gateway invitation pair connect sync"),
    hit(Devices, ("Abgleich", "Sync"), ("Abgleich", "Sync"), "synchronisieren stand iphone sync status"),
    hit(Devices, ("Geräte", "Devices"), ("Gerät hinzufügen", "Add device"), "iphone handy qr code pc koppeln phone pair"),
    hit(Devices, ("KI", "AI"), ("Team-KI verwenden", "Use the team AI"), "ki gateway modell model"),
    hit(Devices, ("Sicherheit", "Security"), ("Wiederherstellungsschlüssel", "Recovery key"), "schlüssel verloren key lost trennen unpair"),
    hit(Updates, ("", ""), ("Version", "Version"), "mindpalace über about"),
    hit(Updates, ("Aktualisierung", "Updates"), ("Nach Updates suchen", "Check for updates"), "update aktualisieren herunterladen upgrade download"),
    hit(Updates, ("Aktualisierung", "Updates"), ("Update-Kanal", "Update channel"), "beta stabil stable"),
    hit(Updates, ("Aktualisierung", "Updates"), ("Automatisch prüfen", "Check automatically"), "update automatisch automatic"),
];

/// Rows matching every word of the query, titles that start with it first.
pub fn search(query: &str) -> Vec<&'static Hit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut found: Vec<(u8, usize, &'static Hit)> = INDEX
        .iter()
        .enumerate()
        .filter_map(|(i, h)| {
            let title = h.title().to_lowercase();
            let hay = format!("{} {} {} {} {}", title, h.title.0.to_lowercase(), h.section().to_lowercase(), h.keys, tab_label(h.tab).to_lowercase());
            if !words.iter().all(|w| hay.contains(w)) {
                return None;
            }
            let rank = if title.starts_with(&q) { 0 } else if title.contains(&q) { 1 } else { 2 };
            Some((rank, i, h))
        })
        .collect();
    found.sort_by_key(|(r, i, _)| (*r, *i));
    found.into_iter().map(|(_, _, h)| h).collect()
}

pub fn tab_label(tab: SettingsTab) -> &'static str {
    match tab {
        General => tr!("Allgemein", "General"),
        Appearance => tr!("Darstellung", "Appearance"),
        Providers => tr!("Provider", "Providers"),
        Usage => tr!("Nutzung", "Usage"),
        Dictation => tr!("Diktieren", "Dictation"),
        Notifications => tr!("Benachrichtigungen", "Notifications"),
        Devices => tr!("Geräte", "Devices"),
        Updates => tr!("Über & Updates", "About & updates"),
    }
}

thread_local! {
    /// Section titles in the order the current settings page built them (scroll target lookup).
    static SECTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The section that lights up after a jump, with a counter so each jump replays the glow.
    static FLASH: RefCell<Option<(String, u64)>> = const { RefCell::new(None) };
}

/// Called by `settings_view::section_with` while a page is built; returns the glow counter if the
/// section is the target of the last jump.
pub fn note_section(title: &str) -> Option<u64> {
    SECTIONS.with(|s| s.borrow_mut().push(title.to_string()));
    FLASH.with(|f| f.borrow().as_ref().filter(|(t, _)| t == title).map(|(_, n)| *n))
}

pub struct SettingsSearch {
    pub input: Entity<InputState>,
    pub query: String,
    /// The settings page's scroll position; its children are the page's sections.
    pub scroll: ScrollHandle,
    /// Section to scroll to once its page is built.
    pub jump: Cell<Option<&'static str>>,
    flash: Option<(&'static str, u64)>,
    _subs: Vec<Subscription>,
}

impl SettingsSearch {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Suchen", "Search")));
        let sub = cx.subscribe_in(&input, window, |this, input, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => {
                this.settings_search.query = input.read(cx).value().to_string();
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                if let Some(h) = search(&this.settings_search.query).first() {
                    this.settings_jump(h, window, cx);
                } else if let Some(tab) = crate::settings_view::nav_matches(&this.settings_search.query).first() {
                    this.settings_tab = *tab;
                    cx.notify();
                }
            }
            _ => {}
        });
        Self { input, query: String::new(), scroll: ScrollHandle::new(), jump: Cell::new(None), flash: None, _subs: vec![sub] }
    }

    /// After a language change.
    pub fn retranslate(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |s, cx| s.set_placeholder(tr!("Suchen", "Search"), window, cx));
    }

    /// Before a settings page is built: forget the last page's sections, arm the glow.
    pub fn begin_page(&self) {
        SECTIONS.with(|s| s.borrow_mut().clear());
        FLASH.with(|f| *f.borrow_mut() = self.flash.map(|(t, n)| (t.to_string(), n)));
    }

    /// After the page is built: scroll a pending jump target to the top.
    pub fn end_page(&self) {
        if let Some(target) = self.jump.take() {
            match SECTIONS.with(|s| s.borrow().iter().position(|t| t == target)) {
                Some(i) => self.scroll.scroll_to_top_of_item(i),
                None => self.scroll.set_offset(point(px(0.), px(0.))),
            }
        }
    }
}

impl Workspace {
    /// Opens the row's tab, scrolls its section into view and lights it up.
    pub fn settings_jump(&mut self, h: &'static Hit, _window: &mut Window, cx: &mut Context<Self>) {
        self.settings_tab = h.tab;
        let ss = &mut self.settings_search;
        let n = ss.flash.map_or(1, |(_, n)| n + 1);
        ss.flash = (!h.section().is_empty()).then_some((h.section(), n));
        ss.scroll.set_offset(point(px(0.), px(0.)));
        ss.jump.set((!h.section().is_empty()).then_some(h.section()));
        if let Some(p) = h.provider {
            self.provider_selected = Some(p.to_string());
        }
        if h.tab == Usage {
            let metric = h.title.1.to_lowercase(); // cost, tokens, limits
            self.update_ui(|u| u.usage_metric = metric, cx);
        }
        cx.notify();
    }

    pub fn clear_settings_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_search.query.clear();
        self.settings_search.input.update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    /// The field at the top of the settings navigation.
    pub fn settings_search_field(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let hover = t.sidebar_row_hover;
        let input = self.settings_search.input.clone();
        div()
            .id("settings-search")
            .flex()
            .h_8()
            .items_center()
            .gap_2()
            .px(r(0.625))
            .rounded_control()
            .border_1()
            .border_color(transparent_black())
            .cursor_text()
            .text_color(t.sidebar_muted_foreground)
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |_, _, window, cx| input.update(cx, |s, cx| s.focus(window, cx))))
            .child(lucide("search").size_4().flex_shrink_0().text_color(t.sidebar_icon))
            .child(div().flex_1().min_w_0().child(gpui_kit::component::input::Input::new(&self.settings_search.input).appearance(false).px_0().t_sm().text_color(t.sidebar_foreground)))
            .when(!self.settings_search.query.is_empty(), |d| {
                d.child(button("settings-search-clear", BtnVariant::GhostMuted, BtnSize::IconMicro, cx).child(lucide("x").size_3()).on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.clear_settings_search(window, cx);
                })))
            })
    }

    /// Matching rows under the filtered tabs: title, and where it lives.
    pub fn settings_search_results(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let q = self.settings_search.query.trim();
        if q.is_empty() {
            return None;
        }
        let t = cx.tokens().clone();
        let hits = search(q);
        let hover = t.sidebar_row_hover;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .pt_2()
                .child(div().px(r(0.625)).pb_1().child(caps(tr!("Einstellungen", "Settings"), &t)))
                .when(hits.is_empty(), |d| d.child(div().px(r(0.625)).t_xs().text_color(t.sidebar_muted_foreground).child(tr!("Keine Treffer.", "No matches."))))
                .children(hits.into_iter().take(12).enumerate().map(|(i, h)| {
                    let place = if h.section().is_empty() || h.section() == h.title() { tab_label(h.tab).to_string() } else { format!("{} › {}", tab_label(h.tab), h.section()) };
                    div()
                        .id(("settings-hit", i))
                        .flex()
                        .flex_col()
                        .px(r(0.625))
                        .py_1()
                        .rounded_control()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .child(div().truncate().t_sm().text_color(t.sidebar_foreground).child(h.title()))
                        .child(div().truncate().mono().t_px(11.5, 15.).text_color(t.faint).child(place))
                        .on_click(cx.listener(move |this, _, window, cx| this.settings_jump(h, window, cx)))
                })),
        )
    }
}

impl Workspace {
    /// MINDPALACE_DEBUG_SETTINGS_SEARCH="kanal" (or "kanal|jump"): opens the settings with the query typed,
    /// optionally jumping to the first hit. For screenshots.
    pub fn debug_settings_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(spec) = std::env::var("MINDPALACE_DEBUG_SETTINGS_SEARCH") else { return };
        let (q, jump) = match spec.split_once('|') {
            Some((q, j)) => (q.to_string(), j == "jump"),
            None => (spec, false),
        };
        self.settings_open = true;
        self.settings_search.input.update(cx, |s, cx| s.set_value(q.clone(), window, cx));
        self.settings_search.query = q.clone();
        if jump && let Some(h) = search(&q).first() {
            self.settings_jump(h, window, cx);
        }
    }
}

/// The language applies to the whole process, and tests run side by side: a test that sets it or
/// expects texts in one language holds this until it ends.
#[cfg(test)]
pub fn test_language(lang: mindpalace_core::i18n::Lang) -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // a test that failed while holding it must not fail the others
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    mindpalace_core::i18n::set_lang(lang);
    guard
}

#[cfg(test)]
mod tests {
    use super::*;
    use mindpalace_core::i18n::Lang;

    #[::core::prelude::v1::test]
    fn finds_rows_across_tabs() {
        let _german = test_language(Lang::De);
        let hits = search("update");
        assert!(hits.iter().any(|h| h.tab == Updates));
        assert_eq!(search("kanal")[0].title(), "Update-Kanal");
        // every word must match
        assert!(search("hell dunkel").iter().all(|h| h.title() == "Farbschema"));
        assert!(search("   ").is_empty());
        assert!(search("xyzzy").is_empty());
    }

    #[::core::prelude::v1::test]
    fn title_prefix_ranks_first() {
        let _german = test_language(Lang::De);
        let hits = search("modell");
        assert!(hits[0].title().to_lowercase().starts_with("modell"));
    }

    #[::core::prelude::v1::test]
    fn sections_are_noted_and_flashed() {
        let mut s = SettingsSearchProbe::default();
        s.flash = Some(("KI", 3));
        FLASH.with(|f| *f.borrow_mut() = s.flash.map(|(t, n)| (t.to_string(), n)));
        SECTIONS.with(|x| x.borrow_mut().clear());
        assert_eq!(note_section("KI"), Some(3));
        assert_eq!(note_section("Speicherort"), None);
        assert_eq!(SECTIONS.with(|x| x.borrow().clone()), vec!["KI".to_string(), "Speicherort".to_string()]);
    }

    #[derive(Default)]
    struct SettingsSearchProbe {
        flash: Option<(&'static str, u64)>,
    }
}
