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

/// One searchable settings row.
pub struct Hit {
    pub tab: SettingsTab,
    /// Section title as passed to `settings_view::section` (the jump target); "" = top of the page.
    pub section: &'static str,
    pub title: &'static str,
    /// Extra words the row is found by.
    pub keys: &'static str,
    /// Providers page: which provider to select.
    pub provider: Option<&'static str>,
}

const fn hit(tab: SettingsTab, section: &'static str, title: &'static str, keys: &'static str) -> Hit {
    Hit { tab, section, title, keys, provider: None }
}

const fn prov(provider: &'static str, title: &'static str, keys: &'static str) -> Hit {
    Hit { tab: SettingsTab::Providers, section: "", title, keys, provider: Some(provider) }
}

use SettingsTab::*;

pub const INDEX: &[Hit] = &[
    hit(General, "KI", "Anbieter", "ki provider claude codex lokal aktiv"),
    hit(General, "KI", "Modell", "ki haiku sonnet opus gpt automatisch"),
    hit(General, "KI", "Ausweichen auf", "fallback ersatz fehler"),
    hit(General, "KI", "Ausweichmodell", "fallback modell"),
    hit(General, "Speicherort", "Datenordner", "ordner pfad speicher daten sicherung backup"),
    hit(General, "Speicherort", "Markdown-Kopie", "markdown md spiegel export datei"),
    hit(Appearance, "Oberfläche", "Schrift und Abstände", "größe schriftgröße zoom kompakt skalierung"),
    hit(Appearance, "Oberfläche", "Punktmatrix-Stil", "punkte punktmatrix dot matrix stil look led hex"),
    hit(Appearance, "", "Farbschema", "theme hell dunkel modus farbe system"),
    prov("claude", "Claude Code", "anthropic anmeldung status programm"),
    prov("codex", "Codex", "openai anmeldung status programm"),
    prov("codex", "CODEX_HOME-Pfad", "codex home verzeichnis"),
    prov("claude", "Programmpfad", "pfad cli binary installieren update"),
    prov("claude", "Denkaufwand", "thinking effort reasoning"),
    prov("claude", "Modelle", "modelle ausblenden liste"),
    prov("local", "Lokales Modell", "server openai kompatibel vllm ollama lm studio"),
    prov("local", "Server-URL", "adresse url lokal"),
    prov("local", "API-Schlüssel", "key token lokal"),
    prov("local", "Anzeigename", "name lokal"),
    prov("local", "Icon", "symbol bild lokal"),
    hit(Usage, "", "Kosten", "nutzung dollar preis api schätzung"),
    hit(Usage, "", "Tokens", "nutzung verbrauch verlauf"),
    hit(Usage, "", "Limits", "nutzung abo kontingent rate limit"),
    hit(Dictation, "Spracherkennung", "Spracherkennung", "diktieren sprache transkription whisper"),
    hit(Dictation, "Spracherkennung", "Sprache", "deutsch englisch automatisch"),
    hit(Dictation, "Server", "Adresse", "server url transkription"),
    hit(Dictation, "Server", "Verbindung testen", "server test"),
    hit(Dictation, "Modelle", "Sprachmodelle", "whisper modell herunterladen lokal"),
    hit(Dictation, "Bedienung", "Taste zum Sprechen", "hotkey tastenkürzel push to talk"),
    hit(Dictation, "Bedienung", "Nach dem Diktieren automatisch ausformulieren", "ausformulieren automatisch"),
    hit(Dictation, "Bedienung", "Schnellerfassung", "quick capture hotkey"),
    hit(Notifications, "Erinnerungen", "Benachrichtigungen", "windows toast erinnerung"),
    hit(Notifications, "Erinnerungen", "Standard-Erinnerung", "fälligkeit uhrzeit erinnerung"),
    hit(Notifications, "Erinnerungen", "Test-Benachrichtigung", "testen"),
    hit(Notifications, "Später-Optionen", "Später-Optionen", "snooze schlummern"),
    hit(Notifications, "Geplant", "Geplante Erinnerungen", "liste"),
    hit(Updates, "", "Version", "mindpalace über"),
    hit(Updates, "Aktualisierung", "Nach Updates suchen", "update aktualisieren herunterladen"),
    hit(Updates, "Aktualisierung", "Update-Kanal", "beta stabil"),
    hit(Updates, "Aktualisierung", "Automatisch prüfen", "update automatisch"),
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
            let title = h.title.to_lowercase();
            let hay = format!("{} {} {} {}", title, h.section.to_lowercase(), h.keys, tab_label(h.tab).to_lowercase());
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
        General => "Allgemein",
        Appearance => "Darstellung",
        Providers => "Provider",
        Usage => "Nutzung",
        Dictation => "Diktieren",
        Notifications => "Benachrichtigungen",
        Updates => "Über & Updates",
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
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Suchen"));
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
        ss.flash = (!h.section.is_empty()).then_some((h.section, n));
        ss.scroll.set_offset(point(px(0.), px(0.)));
        ss.jump.set((!h.section.is_empty()).then_some(h.section));
        if let Some(p) = h.provider {
            self.provider_selected = Some(p.to_string());
        }
        if h.tab == Usage {
            let metric = h.title.to_lowercase();
            let metric = if metric == "kosten" { "cost".to_string() } else { metric };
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
                .child(div().px(r(0.625)).pb_1().child(caps("Einstellungen", &t)))
                .when(hits.is_empty(), |d| d.child(div().px(r(0.625)).t_xs().text_color(t.sidebar_muted_foreground).child("Keine Treffer.")))
                .children(hits.into_iter().take(12).enumerate().map(|(i, h)| {
                    let place = if h.section.is_empty() || h.section == h.title { tab_label(h.tab).to_string() } else { format!("{} › {}", tab_label(h.tab), h.section) };
                    div()
                        .id(("settings-hit", i))
                        .flex()
                        .flex_col()
                        .px(r(0.625))
                        .py_1()
                        .rounded_control()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .child(div().truncate().t_sm().text_color(t.sidebar_foreground).child(h.title))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn finds_rows_across_tabs() {
        let hits = search("update");
        assert!(hits.iter().any(|h| h.tab == Updates));
        assert_eq!(search("kanal")[0].title, "Update-Kanal");
        // every word must match
        assert!(search("hell dunkel").iter().all(|h| h.title == "Farbschema"));
        assert!(search("   ").is_empty());
        assert!(search("xyzzy").is_empty());
    }

    #[::core::prelude::v1::test]
    fn title_prefix_ranks_first() {
        let hits = search("modell");
        assert!(hits[0].title.to_lowercase().starts_with("modell"));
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
