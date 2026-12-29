//! The main window: sidebar, top bar with breadcrumbs and caption buttons, main view.

use crate::state::{Filter, Selection, UiPrefs};
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::{
    ai::{self, Formulated},
    model::{ChatsFile, MindpalaceData},
    providers::Task,
    settings::Settings,
    storage,
};
use std::sync::Arc;
use std::time::Instant;

pub enum Formulating {
    Idle,
    Running,
    /// Proposals waiting for "Speichern" (Capture.tsx drafts).
    /// `drafts` arrive from a background task and become editable `forms` on the next render (draft_form.rs).
    Done { drafts: Vec<mindpalace_core::capture::Draft>, forms: Vec<crate::draft_form::DraftForm>, active: usize, note: String, provider: String, model: Option<String>, secs: f32 },
    Failed(String),
}

pub struct Workspace {
    pub resources: crate::resources::Panel,
    pub settings: Settings,
    pub data: MindpalaceData,
    pub load_error: Option<String>,
    pub selection: Selection,
    pub ui: UiPrefs,
    pub logo: Arc<Image>,
    pub composer: Entity<TextareaState>,
    pub formulating: Formulating,
    pub filter: Filter,
    /// Assignee filter chip: None = all, Some("__none") = without assignee.
    pub assignee_filter: Option<String>,
    /// Entries whose body / subtasks are expanded in the list.
    pub expanded: std::collections::HashSet<String>,
    /// The row under the pointer ("entry:<id>", "topic:<id>"): shows its hover actions.
    pub hovered: Option<String>,
    /// Key of the row whose menu is open (keeps its hover actions visible).
    pub menu_open: Option<String>,
    /// The submenu shown in the open menu (index of its row), select.rs.
    pub menu_sub: Option<usize>,
    /// The open right-click menu (select.rs).
    pub ctx_menu: Option<crate::select::CtxMenu>,
    /// Person cards on the Bearbeiter page that were folded / unfolded by the user (this session).
    pub people_toggled: std::collections::HashSet<String>,
    /// Width of the main area (window minus sidebar), for the Electron app's container-query breakpoints.
    pub main_width: f32,
    /// Window size in px (settings modal and other viewport-sized layouts).
    pub viewport: (f32, f32),
    /// The window's rem size in px (interface size setting).
    pub rem_px: f32,
    /// Window narrower than 760px: the sidebar becomes an overlay (lib/view.ts useNarrow).
    pub narrow: bool,
    /// Overlay sidebar shown (narrow windows).
    pub sidebar_open: bool,
    /// The sidebar's edge is being dragged: distance from the pointer to the edge when it was grabbed.
    pub sidebar_drag: Option<f32>,
    /// Width of the entry rows being rendered (their `@container/entry` breakpoints).
    pub row_width: std::cell::Cell<f32>,
    /// Width of the page column (the `@container/page`, toolbar, stats and composer breakpoints).
    pub page_width: std::cell::Cell<f32>,
    /// The rows of the main view and of the sidebar that are in sight.
    pub main_rows: crate::lazy_rows::LazyArea,
    pub side_rows: crate::lazy_rows::LazyArea,
    /// "Fragen" is open instead of the entry view.
    pub chat_open: bool,
    pub chats: ChatsFile,
    pub current_chat: Option<String>,
    pub chat_composer: Entity<TextareaState>,
    /// "Fragen" state: request in flight, model pick, list search, rename (chat.rs).
    pub chat_ui: crate::chat::ChatUi,
    /// Dictation: recording state, models, settings fields (dictation.rs).
    pub dictation: crate::dictation::DictationUi,
    /// Settings › Provider: path, server and key fields (providers_page.rs).
    pub provider_fields: crate::providers_page::ProviderFields,
    pub settings_open: bool,
    pub settings_tab: crate::settings_view::SettingsTab,
    /// The search field of the settings navigation (settings_search.rs).
    pub settings_search: crate::settings_search::SettingsSearch,
    /// Provider status (claude, codex, local) from the background check; empty while checking.
    pub provider_status: Vec<mindpalace_core::provider_status::ProviderStatus>,
    pub provider_checking: bool,
    pub provider_selected: Option<String>,
    pub local_caps: Vec<mindpalace_core::local_caps::LocalModelCaps>,
    pub usage: Vec<mindpalace_core::usage_limits::ProviderUsage>,
    pub usage_loading: bool,
    /// Settings › Nutzung, cost and token history (usage_history_view.rs).
    pub usage_history: crate::usage_history_view::UsageHistory,
    pub save_scheduled: bool,
    pub save_error: Option<String>,
    pub steps: mindpalace_core::undo::History,
    /// Pairing and sync with the user's other devices (devices_ui.rs).
    pub devices: Arc<mindpalace_core::devices::Devices>,
    pub devices_ui: crate::devices_ui::DevicesUi,
    pub toast: Option<crate::history::Toast>,
    pub toast_seq: u64,
    pub back: Vec<crate::history::Location>,
    pub forward: Vec<crate::history::Location>,
    /// The sidebar's search field and its live query (view.ts search).
    pub connections: crate::resources::Connections,
    pub resource_url: Entity<InputState>,
    pub cloud_query: Entity<InputState>,
    pub search_input: Entity<InputState>,
    pub search: String,
    pub search_archive: bool,
    /// The search text was cleared outside a window callback; the field is emptied on the next render.
    pub search_reset: bool,
    /// The window's own focus: a click outside a text field lands here, so Ctrl+Z, N etc. act on the app.
    pub focus: FocusHandle,
    /// The sidebar's inline field (new topic / task, rename) and its error text.
    pub inline: Option<crate::topics::Inline>,
    pub inline_error: Option<String>,
    pub inline_input: Entity<InputState>,
    /// The entry being edited in place.
    pub edit: Option<crate::editor::EditDraft>,
    /// The subtask being renamed in the list (subtasks.rs).
    pub subtask_edit: Option<crate::subtasks::SubtaskEdit>,
    /// Month shown by each open date picker (year, month0).
    pub picker_cursor: std::collections::HashMap<String, (i32, u32)>,
    /// Composer selects (Capture.tsx topicChoice / kindChoice); None = automatic.
    pub topic_choice: Option<String>,
    pub kind_choice: Option<mindpalace_core::model::EntryKind>,
    /// The open command palette, its field and the highlighted row.
    pub palette: Option<crate::palette::Palette>,
    pub palette_input: Entity<InputState>,
    pub palette_index: usize,
    /// Summary key being generated ("all", "unsorted" or a topic id).
    pub summarizing: Option<String>,
    /// The person editor modal.
    pub person_edit: Option<crate::person_editor::PersonEdit>,
    /// Folder picked in the onboarding.
    pub onboarding_dir: Option<std::path::PathBuf>,
    /// Running / last CLI install per provider id (cli_ui.rs).
    pub cli_install: std::collections::HashMap<String, mindpalace_core::cli_manager::Progress>,
    pub shared: Option<crate::draft_form::DraftForm>,
    pub incoming: std::collections::VecDeque<mindpalace_core::capture::Draft>,
    /// The import dialog (import_dialog.rs).
    pub import: Option<crate::import_dialog::ImportState>,
    /// entry.source for the proposals of an imported message ("outlook", "mail", "teams", "text", "web").
    pub import_source: Option<String>,
    /// "Speichern" was pressed with an empty title in the proposal form: mark the empty ones.
    pub drafts_invalid: bool,
    /// Window::is_maximized as of the last render: the middle caption button shows "restore" then.
    pub maximized: bool,
    /// @-drawer state: tab, highlighted row, "@" position the user closed it at.
    pub mention_kind: crate::mention::MentionKind,
    pub mention_index: usize,
    pub mention_dismissed: Option<usize>,
    /// Reminder scheduler state (reminders_ui.rs).
    pub reminders: crate::reminders_ui::ReminderState,
    /// Hints above the list and AI actions on entries in flight (hints_ui.rs).
    pub hints: crate::hints_ui::HintsUi,
    _subs: Vec<Subscription>,
}

fn composer_placeholder() -> &'static str {
    tr!("Gedanken und Aufgaben einfach aufschreiben … @ für Bearbeiter oder Thema", "Write down thoughts and tasks … @ for an assignee or topic")
}

fn chat_placeholder() -> &'static str {
    tr!("Frag deinen Gedankenpalast … @ für Bearbeiter oder Thema", "Ask your mind palace … @ for an assignee or topic")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum KeyScope {
    Settings,
    Menu,
    Viewer,
    Import,
    Person,
    Palette,
    Onboarding,
    Main,
}

#[derive(Debug, PartialEq, Eq)]
enum KeyAction {
    CloseSettings,
    SearchSettings,
    CloseMenu,
    CloseImport,
    CloseViewer,
    ClosePerson,
    SavePerson,
    ClosePalette,
    MovePalette(i32),
    Workspace,
}

impl KeyScope {
    fn route(self, key: &str, ctrl: bool, workspace_focused: bool, held: bool) -> Option<KeyAction> {
        use KeyAction::*;
        // Holding Escape must not close a dialog and then discard the edit underneath.
        if key == "escape" && held {
            return None;
        }
        Some(match (self, key) {
            (Self::Settings, "escape") => CloseSettings,
            (Self::Settings, "f") if ctrl => SearchSettings,
            (Self::Menu, "escape") => CloseMenu,
            (Self::Import, "escape") => CloseImport,
            (Self::Viewer, "escape") => CloseViewer,
            (Self::Person, "escape") => ClosePerson,
            (Self::Person, "enter") => SavePerson,
            (Self::Palette, "escape") => ClosePalette,
            (Self::Palette, "down") => MovePalette(1),
            (Self::Palette, "up") => MovePalette(-1),
            (Self::Main, _) if workspace_focused || key == "escape" || (ctrl && key == "enter") => Workspace,
            _ => return None,
        })
    }
}

impl Workspace {
    // Match the overlay paint order in render, from front to back.
    fn key_scope(&self) -> KeyScope {
        if self.settings_open {
            KeyScope::Settings
        } else if self.ctx_menu.is_some() {
            KeyScope::Menu
        } else if self.resource_viewer_open() {
            KeyScope::Viewer
        } else if self.shared.is_some() || self.import.is_some() {
            KeyScope::Import
        } else if self.person_edit.is_some() {
            KeyScope::Person
        } else if self.palette.is_some() {
            KeyScope::Palette
        } else if self.needs_onboarding() {
            KeyScope::Onboarding
        } else {
            KeyScope::Main
        }
    }

    pub(crate) fn workspace_keys_active(&self) -> bool {
        self.key_scope() == KeyScope::Main
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load();
        let (data, load_error) = match settings.data_dir() {
            None => (MindpalaceData::default(), None),
            Some(dir) => match storage::load(&dir) {
                Ok(d) => (d.unwrap_or_default(), None),
                Err(e) => (MindpalaceData::default(), Some(format!("{e:#}"))),
            },
        };
        let composer = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 8).placeholder(composer_placeholder()));
        let sub = cx.subscribe_in(&composer, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = ev {
                // Enter with the @-drawer open picks the highlighted row instead of sending
                if !this.mention_enter(crate::mention::MentionField::Composer, window, cx) {
                    this.formulate(window, cx);
                }
            }
        });
        let chats = settings.data_dir().map(|d| storage::load_chats(&d)).unwrap_or_default();
        let chat_composer = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 8).placeholder(chat_placeholder()));
        let chat_ui = crate::chat::ChatUi::new(&chat_composer, window, cx);
        let search_input = cx.new(|cx| InputState::new(window, cx));
        let search_sub = cx.subscribe_in(&search_input, window, |this, input, ev: &InputEvent, _window, cx| {
            if let InputEvent::Change = ev {
                let q = input.read(cx).value().to_string();
                if q != this.search {
                    this.search = q;
                    this.chat_open = false;
                    cx.notify();
                }
            }
        });
        let inline_input = cx.new(|cx| InputState::new(window, cx));
        let inline_sub = cx.subscribe_in(&inline_input, window, |this, input, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => this.submit_inline(window, cx),
            InputEvent::Change => {
                if this.inline_error.take().is_some() {
                    cx.notify();
                }
            }
            InputEvent::Blur => {
                if input.read(cx).value().trim().is_empty() || matches!(this.inline, Some(crate::topics::Inline::Rename { .. })) {
                    this.cancel_inline(cx);
                }
            }
            _ => {}
        });
        let palette_input = cx.new(|cx| InputState::new(window, cx));
        let palette_sub = cx.subscribe_in(&palette_input, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => this.palette_enter(window, cx),
            InputEvent::Change => {
                this.palette_index = 0;
                cx.notify();
            }
            _ => {}
        });
        // The @-drawer reads its keys before any key binding: the text fields bind Tab (indent / focus next)
        // and ↑/↓ themselves, so a root on_key_down never saw them.
        let ws = cx.entity().downgrade();
        let mention_keys = cx.intercept_keystrokes(move |ev, window, cx| {
            let Some(ws) = ws.upgrade() else { return };
            if ws.update(cx, |this, cx| this.workspace_keys_active() && this.mention_key(&ev.keystroke, window, cx)) {
                cx.stop_propagation();
            }
        });
        let dark = cx.tokens().dark;
        let (devices, from_devices) = crate::devices_ui::open();
        let mut this = Self {
            resources: Default::default(),
            settings,
            data,
            load_error,
            selection: Selection::All,
            ui: UiPrefs::load(),
            logo: Arc::new(Image::from_bytes(ImageFormat::Svg, logo_svg(dark).into_bytes())),
            composer,
            formulating: Formulating::Idle,
            filter: Filter::All,
            assignee_filter: None,
            expanded: Default::default(),
            hovered: None,
            menu_open: None,
            menu_sub: None,
            ctx_menu: None,
            people_toggled: Default::default(),
            main_width: 919.,
            viewport: (1200., 800.),
            rem_px: crate::REM,
            narrow: false,
            sidebar_open: false,
            sidebar_drag: None,
            row_width: std::cell::Cell::new(800.),
            page_width: std::cell::Cell::new(800.),
            main_rows: Default::default(),
            side_rows: Default::default(),
            chat_open: false,
            chats,
            current_chat: None,
            chat_composer,
            chat_ui,
            settings_open: false,
            settings_tab: crate::settings_view::SettingsTab::General,
            settings_search: crate::settings_search::SettingsSearch::new(window, cx),
            provider_status: vec![],
            provider_checking: false,
            provider_selected: None,
            local_caps: vec![],
            usage: vec![],
            usage_loading: false,
            usage_history: Default::default(),
            save_scheduled: false,
            save_error: None,
            steps: Default::default(),
            devices,
            devices_ui: crate::devices_ui::DevicesUi::new(window, cx),
            toast: None,
            toast_seq: 0,
            back: vec![],
            forward: vec![],
            connections: Default::default(),
            resource_url: cx.new(|cx| InputState::new(window, cx).placeholder("https://")),
            cloud_query: cx.new(|cx| InputState::new(window, cx)),
            search_input,
            search: String::new(),
            search_archive: false,
            search_reset: false,
            focus: cx.focus_handle(),
            inline: None,
            inline_error: None,
            inline_input,
            edit: None,
            subtask_edit: None,
            picker_cursor: Default::default(),
            topic_choice: None,
            kind_choice: None,
            palette: None,
            palette_input,
            palette_index: 0,
            summarizing: None,
            dictation: crate::dictation::DictationUi::new(window, cx),
            provider_fields: crate::providers_page::ProviderFields::new(window, cx),
            person_edit: None,
            onboarding_dir: None,
            cli_install: Default::default(),
            shared: None,
            incoming: Default::default(),
            import: None,
            import_source: None,
            drafts_invalid: false,
            maximized: false,
            mention_kind: Default::default(),
            mention_index: 0,
            mention_dismissed: None,
            reminders: Default::default(),
            hints: Default::default(),
            _subs: vec![sub, search_sub, inline_sub, palette_sub, mention_keys],
        };
        this.start_devices(from_devices, window, cx);
        // a test must not take the global hotkey, notify, or update the CLIs of the computer it runs on
        let real = !cfg!(test);
        if real {
            this.start_reminders(window, cx);
            crate::quick_capture::register_main(window, cx);
        }
        // Capture.tsx autoFocus: the composer has the keyboard at startup
        this.composer.update(cx, |s, cx| s.focus(window, cx));
        if real {
            this.refresh_provider_status(cx);
            this.auto_update_clis(cx);
            this.refresh_usage(cx);
        }
        this.apply_debug_import(cx);
        this.apply_debug_view();
        this.debug_settings_search(window, cx);
        // MINDPALACE_DEBUG_TOAST="text": an undo toast every few seconds (screenshots)
        if let Ok(text) = std::env::var("MINDPALACE_DEBUG_TOAST") {
            // shown again every 5 s, so a late screenshot still catches one
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(std::time::Duration::from_millis(5000)).await;
                if this.update(cx, |ws, cx| ws.show_toast(text.clone(), crate::history::ToastKind::Undo, cx)).is_err() {
                    break;
                }
            })
            .detach();
        }
        this
    }

    /// MINDPALACE_DEBUG_VIEW="Nordwind|Produkte|Spesen erstellen": open a topic, expand a folder section and an
    /// entry by name. Used to compare screenshots with the Electron app.
    fn apply_debug_view(&mut self) {
        let Ok(spec) = std::env::var("MINDPALACE_DEBUG_VIEW") else { return };
        let mut parts = spec.split('|');
        match parts.next().unwrap_or("") {
            "" => {}
            "@people" => self.selection = Selection::People,
            "@trash" => self.selection = Selection::Trash,
            "@unsorted" => self.selection = Selection::Unsorted,
            "@archive" => self.selection = Selection::Archive(None),
            "@chat" => self.chat_open = true,
            "@settings" => self.settings_open = true,
            "@settings-updates" => {
                self.settings_open = true;
                self.settings_tab = crate::settings_view::SettingsTab::Updates;
            }
            "@settings-notifications" => {
                self.settings_open = true;
                self.settings_tab = crate::settings_view::SettingsTab::Notifications;
            }
            "@settings-appearance" => {
                self.settings_open = true;
                self.settings_tab = crate::settings_view::SettingsTab::Appearance;
            }
            "@settings-providers" => {
                self.settings_open = true;
                self.settings_tab = crate::settings_view::SettingsTab::Providers;
            }
            "@settings-devices" => {
                self.settings_open = true;
                self.settings_tab = crate::settings_view::SettingsTab::Devices;
            }
            "@settings-usage" => {
                self.settings_open = true;
                self.settings_tab = crate::settings_view::SettingsTab::Usage;
            }
            "@settings-dictation" => {
                self.settings_open = true;
                self.settings_tab = crate::settings_view::SettingsTab::Dictation;
            }
            name => {
                if let Some(t) = self.data.topics.iter().find(|t| t.name == name) {
                    self.selection = Selection::Topic(t.id.clone());
                    self.ui.tree_open.insert(t.id.clone());
                }
            }
        }
        if let Some(name) = parts.next().filter(|n| !n.is_empty())
            && let Some(t) = self.data.topics.iter().find(|t| t.name == name)
        {
            self.ui.group_open.insert(t.id.clone());
        }
        if let Some(title) = parts.next().filter(|n| !n.is_empty())
            && let Some(e) = self.data.entries.iter().find(|e| e.title == title)
        {
            self.expanded.insert(e.id.clone());
        }
    }

    /// Checks Claude Code, Codex and the local server in the background (lib/providers.ts refreshStatus).
    pub fn refresh_provider_status(&mut self, cx: &mut Context<Self>) {
        if self.provider_checking {
            return;
        }
        self.provider_checking = true;
        let settings = self.settings.clone();
        cx.spawn(async move |this, cx| {
            let keys = crate::assets::model_icon_keys().clone();
            let (status, caps) = cx
                .background_spawn(async move {
                    let status = mindpalace_core::provider_status::all_provider_status(&settings, settings.codex_home(), settings.local_api_key());
                    let caps = mindpalace_core::local_caps::local_model_caps(&settings, settings.local_api_key(), &keys, false);
                    (status, caps)
                })
                .await;
            this.update(cx, |this, cx| {
                this.provider_status = status;
                crate::ui::set_local_models(&caps);
                this.local_caps = caps;
                this.provider_checking = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn select(&mut self, sel: Selection, cx: &mut Context<Self>) {
        self.remember_location(&crate::history::Location { sel: sel.clone(), chat: false });
        self.resources = Default::default();
        self.selection = sel;
        if !self.search.is_empty() {
            self.search.clear();
            self.search_reset = true;
        }
        self.chat_open = false;
        self.sidebar_open = false;
        self.assignee_filter = None;
        self.hints.stale_only = false;
        cx.notify();
    }

    /// on_hover handler for a row keyed `key`.
    pub fn hover_listener(&self, key: String, cx: &mut Context<Self>) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |this, hovered: &bool, _, cx| {
            // "hover:<key>" is fresh while the row's actions slide in or out (not while its open menu keeps them)
            let note = |ws: &Self, key: &str| {
                if ws.menu_open.as_deref() != Some(key) {
                    crate::ui::note_toggle(&format!("hover:{key}"));
                }
            };
            if *hovered {
                if this.hovered.as_deref() != Some(key.as_str()) {
                    if let Some(old) = this.hovered.clone() {
                        note(this, &old);
                    }
                    note(this, &key);
                    this.hovered = Some(key.clone());
                    cx.notify();
                }
            } else if this.hovered.as_deref() == Some(key.as_str()) {
                note(this, &key);
                this.hovered = None;
                cx.notify();
            }
        })
    }

    pub fn is_hovered(&self, key: &str) -> bool {
        self.hovered.as_deref() == Some(key) || self.menu_open.as_deref() == Some(key)
    }

    /// Changes a value in settings.json (shared with the Electron app) and re-renders.
    pub fn set_setting(&mut self, ptr: &str, value: serde_json::Value, cx: &mut Context<Self>) {
        self.settings.set(ptr, value);
        if let Err(e) = self.settings.save() {
            eprintln!("[settings] save failed: {e:#}");
        }
        cx.notify();
    }

    /// Switches the interface to the chosen language ("system", "de", "en"). Texts follow with the next render; what
    /// is kept as text (placeholders of the fields, fetched status and limits) is renewed here.
    pub fn set_language(&mut self, choice: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set_setting("/language", serde_json::json!(choice), cx);
        let lang = self.settings.language();
        if lang == mindpalace_core::i18n::lang() {
            return;
        }
        mindpalace_core::i18n::set_lang(lang);
        self.composer.update(cx, |s, cx| s.set_placeholder(composer_placeholder(), window, cx));
        self.chat_composer.update(cx, |s, cx| s.set_placeholder(chat_placeholder(), window, cx));
        self.chat_ui.retranslate(window, cx);
        self.settings_search.retranslate(window, cx);
        self.provider_fields.retranslate(window, cx);
        self.refresh_provider_status(cx);
        if !self.usage.is_empty() {
            self.refresh_usage(cx);
        }
        cx.refresh_windows();
    }

    /// Re-resolves the colour tokens after a theme setting changed (and the logo's colour with them).
    pub fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tokens = crate::theme::Tokens::for_settings(&self.settings, window.appearance());
        self.logo = Arc::new(Image::from_bytes(ImageFormat::Svg, logo_svg(tokens.dark).into_bytes()));
        crate::theme::install(tokens, cx);
        window.refresh();
        cx.notify();
    }

    /// NavControls toggleSidebar: overlay on narrow windows, fold/unfold otherwise.
    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.narrow {
            self.sidebar_open = !self.sidebar_open;
            cx.notify();
        } else {
            crate::ui::note_toggle("sidebar");
            self.update_ui(|u| u.sidebar_collapsed = !u.sidebar_collapsed, cx);
        }
    }

    pub fn update_ui(&mut self, f: impl FnOnce(&mut UiPrefs), cx: &mut Context<Self>) {
        f(&mut self.ui);
        self.ui.save();
        cx.notify();
    }

    pub fn toggle_tree(&mut self, key: &str, cx: &mut Context<Self>) {
        crate::ui::note_toggle(&format!("tree:{key}"));
        if !self.ui.tree_open.remove(key) {
            self.ui.tree_open.insert(key.to_string());
        }
        self.ui.save();
        cx.notify();
    }

    pub fn selected_topic(&self) -> Option<&str> {
        match &self.selection {
            Selection::Topic(id) => Some(id),
            _ => None,
        }
    }

    pub fn formulate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.composer.read(cx).value().trim().to_string();
        if note.is_empty() || matches!(self.formulating, Formulating::Running) {
            return;
        }
        // Enter already inserted a newline; keep what was typed
        self.composer.update(cx, |s, cx| s.set_value(note.clone(), window, cx));
        let context_topic = self.topic_choice.clone().or_else(|| self.selected_topic().map(str::to_owned));
        let (forced_kind, forced_topic) = (self.kind_choice, self.topic_choice.clone());
        let prompt = ai::build_formulate_prompt(&note, &self.data, context_topic.as_deref(), mindpalace_core::time::Captured::now());
        let settings = self.settings.clone();
        self.formulating = Formulating::Running;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let res = cx.background_spawn(async move { mindpalace_core::run_ai::run_ai(&settings, Task::Formulate, &prompt, &ai::formulate_schema()) }).await;
            let secs = started.elapsed().as_secs_f32();
            this.update(cx, |this, cx| {
                this.formulating = match res {
                    Ok(ok) => match serde_json::from_value::<Formulated>(ok.data) {
                        Ok(result) if result.entries.is_empty() => Formulating::Failed(tr!("Keine Einträge erkannt. Ergänze deine Notiz oder versuche es erneut.", "No entries detected. Add more detail or try again.").into()),
                        Ok(result) => {
                            let resolved = mindpalace_core::capture::resolve_formulated(result.entries, &this.data);
                            let drafts = mindpalace_core::capture::to_drafts(resolved, &note, &this.data, forced_kind, forced_topic.as_deref(), context_topic.as_deref());
                            Formulating::Done { drafts, forms: vec![], active: 0, note: note.clone(), provider: ok.provider, model: ok.model, secs }
                        }
                        Err(e) => Formulating::Failed(trf!("Antwort unlesbar: {e}", "Couldn't read the AI's answer: {e}")),
                    },
                    Err(e) => Formulating::Failed(e),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Saves the (edited) proposals as entries and clears the composer.
    pub fn accept_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Formulating::Done { forms, active, .. } = &mut self.formulating else { return };
        if let Some(i) = forms.iter().position(|f| !f.title_ok(cx)) {
            *active = i;
            self.drafts_invalid = true;
            cx.notify();
            return;
        }
        let drafts: Vec<_> = forms.iter().map(|f| f.to_draft(cx)).collect();
        let Formulating::Done { note, .. } = std::mem::replace(&mut self.formulating, Formulating::Idle) else { return };
        self.drafts_invalid = false;
        if drafts.is_empty() {
            cx.notify();
            return;
        }
        let time = self.settings.default_reminder_time().to_string();
        let label = if drafts.len() == 1 { trf!("„{}“ angelegt", "Added “{}”", drafts[0].title) } else { trf!("{} Einträge angelegt", "Added {} entries", drafts.len()) };
        let source = self.import_source.take();
        self.commit_toast(label, move |d| {
            let ids = mindpalace_core::capture::add_drafts(d, &drafts, &note, &time);
            for e in d.entries.iter_mut().filter(|e| source.is_some() && ids.contains(&e.id)) {
                e.source = source.clone();
            }
        }, cx);
        self.composer.update(cx, |s, cx| s.set_value("", window, cx));
    }

    /// Saves one proposal on its own; the others stay open. The last one closes the card like "Speichern".
    pub fn accept_draft(&mut self, key: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Formulating::Done { forms, active, note, .. } = &mut self.formulating else { return };
        let Some(i) = forms.iter().position(|f| f.key == key) else { return };
        if !forms[i].title_ok(cx) {
            *active = i;
            self.drafts_invalid = true;
            cx.notify();
            return;
        }
        if forms.len() == 1 {
            self.accept_drafts(window, cx);
            return;
        }
        let draft = forms.remove(i).to_draft(cx);
        *active = (*active).min(forms.len() - 1);
        let note = note.clone();
        let time = self.settings.default_reminder_time().to_string();
        let source = self.import_source.clone();
        let label = trf!("„{}“ angelegt", "Added “{}”", draft.title);
        self.commit_toast(label, move |d| {
            let ids = mindpalace_core::capture::add_drafts(d, &[draft], &note, &time);
            for e in d.entries.iter_mut().filter(|e| source.is_some() && ids.contains(&e.id)) {
                e.source = source.clone();
            }
        }, cx);
    }

    pub fn discard_drafts(&mut self, cx: &mut Context<Self>) {
        self.import_source = None;
        self.drafts_invalid = false;
        self.formulating = Formulating::Idle;
        cx.notify();
    }

    /// Breadcrumbs of the current view: (label, target when clickable).
    fn crumbs(&self) -> Vec<(String, Option<Selection>)> {
        if !self.search.trim().is_empty() {
            return vec![(tr!("Suche", "Search").into(), None)];
        }
        match &self.selection {
            Selection::Topic(id) => {
                let mut v = vec![];
                let mut cur = self.data.topic(id);
                while let Some(t) = cur {
                    v.push((t.name.clone(), Some(Selection::Topic(t.id.clone()))));
                    cur = t.parent_id.as_deref().and_then(|p| self.data.topic(p));
                }
                v.reverse();
                v
            }
            Selection::Archive(topic) => {
                let mut v = vec![(tr!("Archiv", "Archive").to_string(), Some(Selection::Archive(None)))];
                if let Some(id) = topic {
                    v.push((self.data.topic_path(id), None));
                }
                v
            }
            Selection::All => vec![(tr!("Alle Einträge", "All entries").into(), None)],
            Selection::Unsorted => vec![(tr!("Unsortiert", "Unsorted").into(), None)],
            Selection::Trash => vec![(tr!("Papierkorb", "Trash").into(), None)],
            Selection::People => vec![(tr!("Bearbeiter", "Assignees").into(), None)],
        }
    }

    /// NavControls.tsx: fold the sidebar, back / forward.
    pub fn nav_controls(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let nav_btn = |id: &'static str, icon: &str, enabled: bool, cx: &App| {
            // occlude: inside the title bar's drag area (see window_controls)
            button(id, BtnVariant::GhostMuted, BtnSize::IconSm, cx).occlude().when(!enabled, |b| b.opacity(0.64)).child(lucide(icon).size_4())
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_0p5()
            .child(nav_btn("nav-sidebar", "panel-left", true, cx).tip(if self.ui.sidebar_collapsed { tr!("Seitenleiste einblenden (Strg+B)", "Show sidebar (Ctrl+B)") } else { tr!("Seitenleiste ausblenden (Strg+B)", "Hide sidebar (Ctrl+B)") }).on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))))
            .child(nav_btn("nav-back", "arrow-left", !self.back.is_empty(), cx).tip(tr!("Zurück", "Back")).on_click(cx.listener(|this, _, window, cx| this.go_back(window, cx))))
            .child(nav_btn("nav-forward", "arrow-right", !self.forward.is_empty(), cx).tip(tr!("Vorwärts", "Forward")).on_click(cx.listener(|this, _, window, cx| this.go_forward(window, cx))))
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let crumbs = self.crumbs();
        let n = crumbs.len();
        let up: Option<Selection> = match &self.selection {
            Selection::All => None,
            _ if n > 1 => crumbs[n - 2].1.clone(),
            _ => Some(Selection::All),
        };
        div()
            .flex()
            .h(px(40.))
            .min_w_0()
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .pl_2()
            .t_sm()
            .window_control_area(WindowControlArea::Drag)
            .child(self.nav_controls(cx))
            .child(div().w_1p5().flex_shrink_0())
            .child(
                div()
                    .id("crumb-home")
                    .occlude()
                    .flex_shrink_0()
                    .text_color(t.muted_foreground)
                    .when_some(up, |d, sel| d.cursor_pointer().hover(|s| s.text_color(t.foreground)).on_click(cx.listener(move |this, _, _, cx| this.select(sel.clone(), cx))))
                    .child("Mindpalace"),
            )
            .children(crumbs.into_iter().enumerate().map(|(i, (label, target))| {
                let last = i == n - 1;
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap_1p5()
                    .child(div().text_color(a(t.muted_foreground, 0.6)).child("/"))
                    .child(
                        div()
                            .id(("crumb", i))
                            .occlude()
                            .truncate()
                            .when(last, |d| d.medium().text_color(t.foreground))
                            .when(!last, |d| {
                                d.text_color(t.muted_foreground)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(t.foreground))
                                    .when_some(target, |d, sel| d.on_click(cx.listener(move |this, _, _, cx| this.select(sel.clone(), cx))))
                            })
                            .child(label),
                    )
            }))
            .child(div().flex_1().h_full())
            .child(window_controls(self.maximized, &t))
    }
}

/// Caption buttons like DevBench's windowChrome.ts: 46px wide, Segoe Fluent Icons 10px, red close.
///
/// GPUI answers WM_NCHITTEST with the FIRST window-control hitbox under the mouse, and the title bar's
/// `Drag` hitbox comes before its children: every clickable element inside a drag bar must `.occlude()`,
/// otherwise Windows treats the press as a caption drag (hover still works, the click never arrives).
pub fn window_controls(maximized: bool, t: &crate::theme::Tokens) -> impl IntoElement {
    let fg = a(t.foreground, 0.85);
    let btn = |id: &'static str, glyph: char, area: WindowControlArea, close: bool| {
        div()
            .id(id)
            .flex()
            .h_full()
            .w(px(46.))
            .occlude()
            .items_center()
            .justify_center()
            .font_family("Segoe Fluent Icons")
            .text_size(px(10.))
            .text_color(fg)
            .window_control_area(area)
            .map(|d| {
                if close {
                    d.hover(|s| s.bg(rgb(0xc42b1c)).text_color(white())).active(|s| s.bg(rgb(0xb3261a)).text_color(white()))
                } else {
                    d.hover(|s| s.bg(hsla(0., 0., 0.5, 0.18))).active(|s| s.bg(hsla(0., 0., 0.5, 0.28)))
                }
            })
            .child(glyph.to_string())
    };
    div()
        .flex()
        .h_full()
        .flex_shrink_0()
        .child(btn("win-min", '\u{E921}', WindowControlArea::Min, false))
        .child(btn("win-max", if maximized { '\u{E923}' } else { '\u{E922}' }, WindowControlArea::Max, false))
        .child(btn("win-close", '\u{E8BB}', WindowControlArea::Close, true))
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_draft_forms(window, cx);
        if self.shared.is_none() && !self.needs_onboarding() && !self.settings_open && let Some(draft) = self.incoming.pop_front() {
            window.focus(&self.focus, cx);
            self.shared = Some(crate::draft_form::DraftForm::new(draft, window, cx));
        }
        self.maximized = window.is_maximized();
        let t = cx.tokens().clone();
        let vw = f32::from(window.viewport_size().width);
        self.viewport = (vw, f32::from(window.viewport_size().height));
        self.rem_px = f32::from(window.rem_size());
        self.narrow = vw < 760.;
        if !self.narrow {
            self.sidebar_open = false;
        }
        let docked = !self.narrow && !self.ui.sidebar_collapsed;
        self.main_width = vw - if docked { self.sidebar_w() } else { 0. };
        if std::mem::take(&mut self.search_reset) {
            self.search_input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        div()
            .relative()
            .flex()
            .size_full()
            .bg(t.background)
            .text_color(t.foreground)
            .font_family("Funnel Sans")
            .t_base()
            .track_focus(&self.focus)
            // Outlook / Explorer files dropped on the window are imported (importer.ts importFromDrop)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.import_files(paths.paths().to_vec(), cx)))
            .map(|d| crate::dictation::keys(d, cx))
            // like a browser: pressing anywhere takes the keyboard away from a text field (a field that was hit
            // focuses itself again afterwards, in the bubble phase)
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                window.focus(&this.focus, cx);
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let k = &ev.keystroke;
                let m = &k.modifiers;
                let scope = this.key_scope();
                let ctrl = m.control && !m.alt && !m.platform;
                let Some(action) = scope.route(&k.key, ctrl, this.focus.is_focused(window), ev.is_held) else { return };
                match action {
                    KeyAction::CloseSettings => {
                        this.settings_open = false;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                    KeyAction::SearchSettings => {
                        this.settings_search.input.update(cx, |s, cx| s.focus(window, cx));
                    }
                    KeyAction::CloseMenu => this.close_ctx_menu(cx),
                    KeyAction::CloseImport => {
                        if this.shared.take().is_none() {
                            this.import = None;
                        }
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                    KeyAction::ClosePerson => this.close_person_editor(window, cx),
                    KeyAction::CloseViewer => this.close_resource_viewer(cx),
                    KeyAction::SavePerson => this.save_person(window, cx),
                    KeyAction::ClosePalette => this.close_palette(window, cx),
                    KeyAction::MovePalette(delta) => this.palette_move(delta, cx),
                    KeyAction::Workspace => {
                        if k.key == "escape" && this.subtask_edit.is_some() {
                            this.cancel_subtask_edit(window, cx);
                        } else if ctrl && k.key == "enter" && this.edit.is_some() {
                            this.save_edit(window, cx);
                        } else if ctrl && m.shift && k.key == "v" {
                            this.import_from_clipboard(cx);
                        } else if ctrl && k.key == "k" {
                            this.open_palette(crate::palette::Palette::Jump, window, cx);
                        } else if ctrl && !m.shift && k.key == "b" {
                            this.toggle_sidebar(cx);
                        } else if ctrl && k.key == "f" {
                            this.focus_search(window, cx);
                        } else if ctrl && !m.shift && k.key == "z" {
                            this.undo(cx);
                        } else if ctrl && (k.key == "y" || (m.shift && k.key == "z")) {
                            this.redo(cx);
                        } else if m.alt && !m.control && !m.platform && k.key == "left" {
                            this.go_back(window, cx);
                        } else if m.alt && !m.control && !m.platform && k.key == "right" {
                            this.go_forward(window, cx);
                        } else if !m.platform && !m.control && !m.alt && k.key == "n" {
                            this.open_new_note(window, cx);
                        } else if k.key == "escape" && this.edit.is_some() {
                            this.cancel_edit(window, cx);
                        } else if k.key == "escape" && this.inline.is_some() {
                            this.cancel_inline(cx);
                        } else if k.key == "escape" && !this.search.is_empty() {
                            this.clear_search(window, cx);
                            cx.notify();
                        } else if k.key == "escape" && this.sidebar_open {
                            this.sidebar_open = false;
                            cx.notify();
                        } else {
                            return;
                        }
                    }
                }
                cx.stop_propagation();
            }))
            .when(self.needs_onboarding(), |d| d.child(self.render_onboarding(cx)).child(div().absolute().top_0().right_0().h(px(40.)).child(window_controls(self.maximized, &t))))
            .when(!self.narrow && !self.needs_onboarding(), |d| {
                // folding the docked sidebar (Ctrl+B, the toggle) slides it in or out over 200ms: a clip whose width
                // runs between 0 and the sidebar's, the sidebar itself keeps its width
                let w = self.sidebar_w();
                if crate::ui::just_toggled("sidebar") {
                    let opening = docked;
                    d.child(div().h_full().flex_shrink_0().overflow_hidden().child(self.render_sidebar(cx)).with_animation(
                        ("sidebar-fold", opening as usize),
                        Animation::new(crate::ui::anim_ms(200)).with_easing(ease_out_quint()),
                        move |el, t| el.w(px(w * if opening { t } else { 1. - t })),
                    ))
                } else if docked {
                    d.child(self.render_sidebar(cx))
                } else {
                    d
                }
            })
            .map(|d| {
                if self.needs_onboarding() {
                    d
                } else if self.chat_open {
                    d.child(crate::ui::enter(div().flex().flex_1().min_w_0().child(self.render_chat(window, cx)), "chat-open", 240, 10.))
                } else {
                    d.child(div().flex().flex_col().min_w_0().flex_1().bg(t.background).child(self.top_bar(cx)).child(self.render_main(window, cx)))
                }
            })
            .when(docked && !self.needs_onboarding(), |d| d.children(self.sidebar_resizer(cx)))
            .when(self.sidebar_open, |d| {
                // narrow window: the sidebar slides over the page, a dim layer closes it
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        // App.tsx: animate-in slide-in-from-left-4 fade-in duration-150
                        .child(
                            div()
                                .h_full()
                                .max_w(relative(0.85))
                                .shadow(vec![BoxShadow { color: hsla(0., 0., 0., 0.25), offset: point(px(0.), px(25.)), blur_radius: px(50.), spread_radius: px(-12.), inset: false }])
                                .child(self.render_sidebar(cx))
                                .with_animation("sidebar-overlay", Animation::new(crate::ui::anim_ms(150)).with_easing(ease_out_quint()), |el, d| {
                                    el.opacity(d).relative().left(px(-16. * (1. - d)))
                                }),
                        )
                        .child(
                            div()
                                .id("sidebar-dim")
                                .flex_1()
                                .h_full()
                                .bg(hsla(0., 0., 0., 0.25))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sidebar_open = false;
                                    cx.notify();
                                }))
                                .with_animation("sidebar-dim", Animation::new(crate::ui::anim_ms(150)), |el, d| el.opacity(d)),
                        ),
                )
            })
            .child(crate::smooth_scroll::interceptor())
            .children(self.render_dictation_bubble())
            .children(self.render_palette(cx))
            .children(self.render_person_editor(cx))
            .children(self.render_import_dialog(cx))
            .children(self.render_shared(cx))
            .children(self.render_resource_viewer(cx))
            .children(self.render_toast(cx))
            .children(self.render_ctx_menu(cx))
            .when(self.settings_open, |d| {
                // Caption buttons stay on top of modals (Electron renders WindowControls last, above everything).
                d.child(self.render_settings(cx)).child(div().absolute().top_0().right_0().h(px(40.)).child(window_controls(self.maximized, &t)))
            })
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::{KeyAction::*, KeyScope::*};

    #[test]
    fn child_fields_keep_typing_navigation_and_clipboard_keys() {
        let keys = [("n", false), ("left", false), ("right", false), ("v", true), ("z", true),
            ("y", true), ("b", true), ("k", true), ("f", true)];
        for (key, ctrl) in keys {
            assert_eq!(Main.route(key, ctrl, false, false), None, "{key}");
            assert_eq!(Main.route(key, ctrl, true, false), Some(Workspace), "{key}");
            for scope in [Menu, Viewer, Import, Person, Palette, Onboarding] {
                assert_eq!(scope.route(key, ctrl, true, false), None, "{scope:?} {key}");
            }
        }
        assert_eq!(Main.route("enter", true, false, false), Some(Workspace));
    }

    #[test]
    fn dialog_keys_and_escape_repeat() {
        assert_eq!(Settings.route("f", true, false, false), Some(SearchSettings));
        assert_eq!(Settings.route("k", true, true, false), None);
        assert_eq!(Palette.route("down", false, false, true), Some(MovePalette(1)));
        assert_eq!(Person.route("enter", false, false, false), Some(SavePerson));
        let actions = [(Settings, CloseSettings), (Menu, CloseMenu), (Viewer, CloseViewer), (Import, CloseImport),
            (Person, ClosePerson), (Palette, ClosePalette), (Main, Workspace)];
        for (scope, action) in actions {
            assert_eq!(scope.route("escape", false, false, false), Some(action));
            assert_eq!(scope.route("escape", false, true, true), None);
        }
    }
}
