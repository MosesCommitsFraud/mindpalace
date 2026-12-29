//! Settings dialog (SettingsDialog.tsx + db/settings/settingsLayout.tsx + db/AppModal.tsx).

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::select::{SelectOption, select};
use crate::workspace::Workspace;
use serde_json::json;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SettingsTab {
    General,
    Appearance,
    Providers,
    Usage,
    Dictation,
    Notifications,
    Devices,
    Updates,
}

/// Settings modal geometry in px (see `Workspace::settings_frame`).
#[derive(Clone, Copy)]
pub struct SettingsFrame {
    pub pad_x: f32,
    pub pad_top: f32,
    pub pad_bottom: f32,
    pub modal_w: f32,
    pub modal_h: f32,
    pub nav_w: f32,
    pub page_px: f32,
    /// Width of the page column (the `@container` of settings pages).
    pub content_w: f32,
    /// False below 640px: the modal fills the window without border or rounding.
    pub framed: bool,
}

fn nav() -> [(SettingsTab, &'static str, &'static str); 8] {
    [
    (SettingsTab::General, tr!("Allgemein", "General"), "settings-2"),
    (SettingsTab::Appearance, tr!("Darstellung", "Appearance"), "palette"),
    (SettingsTab::Providers, tr!("Anbieter", "Providers"), "bot"),
    (SettingsTab::Usage, tr!("Nutzung", "Usage"), "chart-column"),
    (SettingsTab::Dictation, tr!("Diktieren", "Dictation"), "mic"),
    (SettingsTab::Notifications, tr!("Benachrichtigungen", "Notifications"), "bell"),
    (SettingsTab::Devices, tr!("Geräte", "Devices"), "monitor-smartphone"),
    (SettingsTab::Updates, tr!("Über & Updates", "About & updates"), "info"),
    ]
}

/// The nav in groups that fit this app (user, 2026-12-08: less generic): how you capture, the AI behind it, the app.
fn nav_groups() -> [(&'static str, &'static [SettingsTab]); 3] {
    [
    (tr!("Erfassen", "Capture"), &[SettingsTab::General, SettingsTab::Dictation, SettingsTab::Notifications]),
    (tr!("KI", "AI"), &[SettingsTab::Providers, SettingsTab::Usage]),
    ("App", &[SettingsTab::Devices, SettingsTab::Appearance, SettingsTab::Updates]),
    ]
}

/// Tabs whose name contains the query (Electron's nav filter).
pub fn nav_matches(query: &str) -> Vec<SettingsTab> {
    let q = query.trim().to_lowercase();
    nav().iter().filter(|n| q.is_empty() || n.1.to_lowercase().contains(&q)).map(|n| n.0).collect()
}

/// Settings section (Hex / OpenCode): a muted label above a raised card of hairline-divided rows.
pub fn section(title: &str, rows: Vec<AnyElement>, t: &crate::theme::Tokens) -> Div {
    section_with(title, None, None, rows, t)
}

/// Section with a description under the label and an action at the right of the label row.
pub fn section_with(title: &str, description: Option<&str>, action: Option<AnyElement>, rows: Vec<AnyElement>, t: &crate::theme::Tokens) -> Div {
    let mut card = surface_card(t);
    for (i, r) in rows.into_iter().enumerate() {
        // dividers start and end on the text column (not edge to edge): the plate reads as one surface
        card = card.child(div().when(i > 0, |d| d.child(div().mx_4().h_px().bg(a(t.border, 0.7)))).child(r));
    }
    // the target of a settings search lights up and fades back to a hairline
    let card = match crate::settings_search::note_section(title) {
        Some(n) => {
            let (fg, base) = (t.foreground, t.border);
            card.with_animation(SharedString::from(format!("section-glow-{title}-{n}")), Animation::new(crate::ui::anim_ms(1600)).with_easing(ease_in_out), move |el, d| {
                let k = 1. - d;
                el.border_color(over(a(fg, 0.55 * k), base)).shadow(vec![BoxShadow { color: a(fg, 0.18 * k), offset: point(px(0.), px(0.)), blur_radius: px(14.), spread_radius: px(0.), inset: false }])
            })
            .into_any_element()
        }
        None => card.into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_wrap()
                .min_h_6()
                .items_end()
                .justify_between()
                .gap_x_4()
                .gap_y_0p5()
                .px_1()
                .child(div().flex().flex_1().min_w(rems(8.)).min_h_6().items_center().gap_2().child(caps(title, t)).child(div().flex_1().h_px().bg(a(t.border, 0.8))))
                .when_some(action, |d, a| d.child(div().flex().min_h_6().items_center().justify_end().child(a)))
                .when_some(description, |d, s| d.child(div().w_full().t_xs().text_color(a(t.muted_foreground, 0.85)).child(s.to_string()))),
        )
        .child(card)
}

thread_local! {
    /// Whether the rows being built are narrower than 32rem (`set_row_width`).
    static ROW_STACKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tells `setting_row` how wide the card its rows sit in is (px, border included), set by the page before it
/// builds them. Like Electron's @container/settings-row, rows under 32rem of content stack the control below
/// the text.
pub fn set_row_width(card_w: f32, rem: f32) {
    ROW_STACKED.with(|s| s.set(card_w - 2. - 2. * rem < 32. * rem));
}

/// Settings row: title and description on the left, the control on the right; 48px minimum like Hex. Narrow
/// cards (see `set_row_width`) put the control below.
pub fn setting_row(title: impl IntoElement, description: Option<String>, status: Option<AnyElement>, control: Option<AnyElement>, t: &crate::theme::Tokens) -> AnyElement {
    let stacked = ROW_STACKED.with(|s| s.get());
    div()
        .min_h_12()
        .px_4()
        .py_2p5()
        .flex()
        .map(|d| if stacked { d.flex_col().items_start().gap_3() } else { d.items_center().gap_6() })
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().flex().min_h_5().items_center().gap_1p5().t_sm().medium().text_color(t.foreground).child(title))
                .when_some(description, |d, s| d.child(div().max_w(rems(40.)).t_xs().line_height(rems(1.1)).text_color(t.muted_foreground).child(s)))
                .when_some(status, |d, s| d.child(div().pt_0p5().t_xs().text_color(t.muted_foreground).child(s))),
        )
        .when_some(control, |d, c| {
            d.child(div().flex().flex_shrink_0().min_w_0().max_w_full().items_center().when(!stacked, |d| d.justify_end()).gap_2().child(c))
        })
        .into_any_element()
}

/// Select trigger for settings rows (see `select::trigger_field`).
pub fn select_trigger(id: impl Into<ElementId>, icon: Option<gpui_kit::component::Icon>, label: String, width: Rems, cx: &App) -> Stateful<Div> {
    crate::select::trigger_field(id, icon, label, width, cx)
}

/// A compact switch: 30×18, foreground track when on, thumb slides with a short ease.
pub fn switch(id: impl Into<ElementId>, checked: bool, cx: &App) -> Stateful<Div> {
    let t = cx.tokens();
    let id: ElementId = id.into();
    let (w, h, k) = (30., 18., 14.);
    let off = if t.dark { a(t.foreground, 0.16) } else { hsla(0., 0., 0.84, 1.) };
    div()
        .id(id.clone())
        .relative()
        .flex_shrink_0()
        .w(px(w))
        .h(px(h))
        .cursor_pointer()
        .rounded_full()
        .bg(if checked { t.primary } else { off })
        .child(
            div()
                .absolute()
                .top(px((h - k) / 2.))
                .size(px(k))
                .rounded_full()
                .bg(if checked { t.primary_foreground } else if t.dark { hsla(0., 0., 0.92, 1.) } else { t.card })
                .shadow(vec![BoxShadow { color: hsla(0., 0., 0., 0.18), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false }])
                .with_animation((id, if checked { "on" } else { "off" }), Animation::new(crate::ui::anim_ms(140)).with_easing(ease_out_quint()), move |el, d| {
                    let (from, to) = if checked { (2., w - k - 2.) } else { (w - k - 2., 2.) };
                    el.left(px(from + (to - from) * d))
                }),
        )
}

impl Workspace {
    /// SettingsDialog fallbackModelOptions: "" keeps the provider's own setting, then its current models.
    fn fallback_model_options(&self, id: &str) -> Vec<SelectOption> {
        use mindpalace_core::model_catalog as catalog;
        let s = &self.settings;
        let current = s.fallback_model().to_string();
        let own = if id == "local" {
            let m = s.local_model();
            if m.is_empty() { self.local_caps.first().map(|c| c.id.clone()).unwrap_or_default() } else { m.to_string() }
        } else if id == "gateway" {
            self.team_model()
        } else {
            let d = s.provider(id).model_default;
            catalog::find(id, &d).map(|m| m.name.clone()).unwrap_or(if d.is_empty() { tr!("CLI-Standard", "CLI default").into() } else { d })
        };
        let mut models: Vec<SelectOption> = if id == "local" {
            self.local_caps.iter().map(|c| SelectOption::new(c.id.clone(), c.id.clone())).collect()
        } else if id == "gateway" {
            self.devices_ui.models.iter().map(|m| SelectOption::new(m.clone(), m.clone())).collect()
        } else {
            catalog::catalog_models(id).into_iter().filter(|m| !m.legacy() || m.slug == current).map(|m| SelectOption::new(m.slug.clone(), m.name.clone())).collect()
        };
        if !current.is_empty() && !models.iter().any(|m| m.value == current) {
            models.insert(0, SelectOption::new(current.clone(), current.clone()));
        }
        let first = SelectOption::new("", if own.is_empty() { tr!("Eingestelltes Modell", "Same model as set").to_string() } else { trf!("Eingestelltes Modell ({own})", "Selected model ({own})") });
        std::iter::once(first).chain(models).collect()
    }

    /// "Ändern …": saves the data where it is, then switches to the picked folder and loads (or starts) the data there.
    fn change_data_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(tr!("Ordner wählen", "Choose folder").into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(dir) = paths.into_iter().next() else { return };
            this.update(cx, |this, cx| {
                if this.settings.data_dir().as_deref() == Some(dir.as_path()) {
                    return;
                }
                if let Some(old) = this.settings.data_dir()
                    && let Err(e) = mindpalace_core::storage::save_all(&old, &this.data, this.settings.markdown_mirror())
                {
                    this.show_toast(trf!("Speichern fehlgeschlagen: {e:#}", "Couldn't save: {e:#}"), crate::history::ToastKind::Plain, cx);
                    return;
                }
                this.onboarding_dir = Some(dir.clone());
                this.finish_onboarding(cx);
                this.onboarding_dir = None;
                this.current_chat = None;
                this.show_toast(trf!("Datenordner: {}", "Data folder: {}", dir.display()), crate::history::ToastKind::Plain, cx);
            })
            .ok();
        })
        .detach();
    }

    fn dictation_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use mindpalace_core::speech_models::{catalog, key_label};
        let t = cx.tokens().clone();
        let s = &self.settings;
        let engine = s.dictation_engine();
        let language = s.dictation_language();
        let active = s.dictation_local_model();
        let engine_label = match engine {
            "off" => tr!("Aus", "Off"),
            "server" => tr!("Server (OpenAI-kompatibel)", "Server (OpenAI-compatible)"),
            _ => tr!("Lokal (eingebaut)", "Local (built in)"),
        };
        let engine_desc = match engine {
            "server" => tr!("Ein Server mit OpenAI-kompatibler Schnittstelle, z. B. vLLM mit Cohere Transcribe.", "A server with an OpenAI-compatible API, e.g. vLLM with Cohere Transcribe."),
            "local" => tr!("Eingebaut: transkribiert wie Hex komplett lokal auf diesem PC, ohne Server und ohne zusätzliche App.", "Built in: like Hex, transcribes entirely on this PC, without a server or another app."),
            _ => tr!("Aus: Das Mikrofon wird im Eingabefeld nicht angezeigt.", "Off: the microphone is not shown in the input field."),
        };
        let lang_label = match language {
            "en" => tr!("Englisch", "English"),
            "auto" => tr!("Automatisch erkennen", "Detect automatically"),
            _ => tr!("Deutsch", "German"),
        };
        let mut out = vec![section_with(
            tr!("Diktieren", "Dictation"),
            None,
            None,
            vec![
                setting_row(
                    tr!("Spracherkennung", "Speech recognition"),
                    Some(engine_desc.into()),
                    None,
                    Some(
                        select(
                            "dict-engine",
                            select_trigger("dict-engine-t", None, engine_label.into(), rems(14.), cx), rems(14.),
                            vec![SelectOption::new("off", tr!("Aus", "Off")), SelectOption::new("server", tr!("Server (OpenAI-kompatibel)", "Server (OpenAI-compatible)")), SelectOption::new("local", tr!("Lokal (eingebaut)", "Local (built in)"))],
                            engine,
                            |ws, v, cx| ws.set_setting("/dictation/engine", json!(v), cx),
                            cx,
                        )
                        .into_any_element(),
                    ),
                    &t,
                ),
                setting_row(
                    tr!("Sprache", "Language"),
                    None,
                    None,
                    Some(
                        select(
                            "dict-lang",
                            select_trigger("dict-lang-t", None, lang_label.into(), rems(14.), cx), rems(14.),
                            vec![SelectOption::new("de", tr!("Deutsch", "German")), SelectOption::new("en", tr!("Englisch", "English")), SelectOption::new("auto", tr!("Automatisch erkennen", "Detect automatically"))],
                            language,
                            |ws, v, cx| ws.set_setting("/dictation/language", json!(v), cx),
                            cx,
                        )
                        .into_any_element(),
                    ),
                    &t,
                ),
            ],
            &t,
        )
        .into_any_element()];
        let test_status = |cx: &App| -> Option<AnyElement> {
            let t = cx.tokens();
            let d = &self.dictation;
            if d.testing {
                return Some(div().t_xs().text_color(t.muted_foreground).child(tr!("Teste …", "Testing …")).into_any_element());
            }
            d.test_result.as_ref().map(|r| match r {
                Ok(m) => div().t_xs().text_color(t.success_foreground).child(m.clone()).into_any_element(),
                Err(e) => div().t_xs().text_color(t.destructive_foreground).child(e.clone()).into_any_element(),
            })
        };
        if engine == "server" {
            let field = |input: &Entity<gpui_kit::component::input::InputState>, t: &crate::theme::Tokens| {
                div()
                    .w(rems(16.))
                    .h_8()
                    .flex()
                    .items_center()
                    .rounded_lg()
                    .border_1()
                    .border_color(t.input)
                    .bg(if t.dark { a(t.input, 0.32) } else { t.background })
                    .px_2p5()
                    .child(gpui_kit::component::input::Input::new(input).appearance(false).px_0().t_sm())
                    .into_any_element()
            };
            let d = &self.dictation;
            let status = test_status(cx);
            out.push(
                section(
                    "Server",
                    vec![
                        setting_row(tr!("Adresse", "Address"), Some(tr!("Basis-URL, meist mit /v1.", "Base URL, usually with /v1.").into()), None, Some(field(&d.server_url, &t)), &t),
                        setting_row(tr!("Modell", "Model"), None, None, Some(field(&d.server_model, &t)), &t),
                        setting_row(tr!("API-Schlüssel", "API key"), None, None, Some(field(&d.server_key, &t)), &t),
                        setting_row(
                            tr!("Verbindung testen", "Test connection"),
                            None,
                            status,
                            Some(
                                button("test-server", BtnVariant::Outline, BtnSize::Default, cx)
                                    .h_7()
                                    .when(d.testing, |b| b.opacity(0.6))
                                    .child(tr!("Verbindung testen", "Test connection"))
                                    .on_click(cx.listener(|ws, _, _, cx| ws.test_dictation(cx)))
                                    .into_any_element(),
                            ),
                            &t,
                        ),
                    ],
                    &t,
                )
                .into_any_element(),
            );
        }
        if engine == "local" {
            use mindpalace_dictation::models::{self as dm, ProgressState};
            let active = dm::model_or_default(active).id.clone();
            let show_all = self.dictation.show_all;
            let matching: Vec<_> = catalog().iter().filter(|m| show_all || m.supports(language) || m.id == active).collect();
            let hidden = catalog().iter().filter(|m| !(m.supports(language) || m.id == active)).count();
            let mut rows: Vec<AnyElement> = matching
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    let is_active = m.id == active;
                    let installed = dm::is_installed(m);
                    let progress = self.dictation.downloads.get(&m.id).map(|(p, _)| p.clone());
                    let running = progress.as_ref().is_some_and(|p| matches!(p.state, ProgressState::Downloading | ProgressState::Verifying));
                    let title = div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(m.name.clone())
                        .when(is_active, |d| d.child(div().flex().h_5().items_center().gap_1p5().px_1().child(crate::ui::caps(tr!("Aktiv", "Active"), &t).text_color(t.foreground))));
                    let mut desc = format!("{}{}", m.note().map(|n| format!("{n} ")).unwrap_or_default(), m.facts());
                    let status: Option<AnyElement> = progress.as_ref().and_then(|p| match p.state {
                        ProgressState::Error => Some(div().t_xs().text_color(t.destructive_foreground).child(p.message.clone().unwrap_or_default()).into_any_element()),
                        ProgressState::Downloading | ProgressState::Verifying => p.message.clone().map(|msg| div().t_xs().text_color(t.muted_foreground).child(msg).into_any_element()),
                        _ => None,
                    });
                    let id = m.id.clone();
                    let control = if running {
                        let p = progress.clone().expect("running");
                        let frac = if p.total > 0 { p.received as f32 / p.total as f32 } else { 0. };
                        let label = if p.state == ProgressState::Verifying { tr!("Prüfe …", "Checking …").to_string() } else { format!("{} %", (frac * 100.).floor()) };
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(rems(8.)).child(crate::dotscope::meter(format!("dl-{}", m.id), frac, None, &t)))
                            .child(div().w(rems(3.)).t_xs().text_color(t.muted_foreground).child(label))
                            .child(
                                button(("cancel-model", i), BtnVariant::GhostMuted, BtnSize::IconSm, cx)
                                    .child(lucide("x").size_4())
                                    .on_click(cx.listener(move |ws, _, _, cx| ws.cancel_download(&id, cx))),
                            )
                            .into_any_element()
                    } else if installed {
                        let (use_id, del_id) = (m.id.clone(), m.id.clone());
                        div()
                            .flex()
                            .gap_2()
                            .when(!is_active, |d| {
                                d.child(
                                    button(("use-model", i), BtnVariant::Outline, BtnSize::Default, cx)
                                        .h_7()
                                        .child(tr!("Verwenden", "Use"))
                                        .on_click(cx.listener(move |ws, _, _, cx| ws.set_setting("/dictation/localModel", json!(use_id), cx))),
                                )
                            })
                            .child(
                                button(("del-model", i), BtnVariant::GhostMuted, BtnSize::IconSm, cx)
                                    .child(lucide("trash").size_4())
                                    .on_click(cx.listener(move |ws, _, _, cx| ws.delete_model(&del_id, cx))),
                            )
                            .into_any_element()
                    } else {
                        let partial = dm::partial_bytes(m) > 0;
                        if partial {
                            desc = trf!("{desc}, teilweise geladen", "{desc}, partly downloaded");
                        }
                        button(("load-model", i), BtnVariant::Outline, BtnSize::Default, cx)
                            .h_7()
                            .child(lucide("download").size_4())
                            .child(if partial { tr!("Fortsetzen", "Resume") } else { tr!("Laden", "Download") })
                            .on_click(cx.listener(move |ws, _, _, cx| ws.download_model(&id, cx)))
                            .into_any_element()
                    };
                    setting_row(title, Some(desc), status, Some(control), &t)
                })
                .collect();
            if hidden > 0 {
                rows.push(setting_row(
                    if show_all { tr!("Nur passende Modelle zeigen", "Show matching models only").to_string() } else { trf!("{hidden} weitere Modelle für andere Sprachen", "{hidden} more models for other languages") },
                    None,
                    None,
                    Some(
                        button("show-all-models", BtnVariant::GhostMuted, BtnSize::Default, cx)
                            .h_7()
                            .child(if show_all { tr!("Weniger", "Less") } else { tr!("Alle anzeigen", "Show all") })
                            .on_click(cx.listener(|ws, _, _, cx| {
                                ws.dictation.show_all = !ws.dictation.show_all;
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                    &t,
                ));
            }
            let status = test_status(cx);
            rows.push(setting_row(
                tr!("Testen", "Test"),
                None,
                status,
                Some(
                    button("test-dictation", BtnVariant::Outline, BtnSize::Default, cx)
                        .h_7()
                        .when(self.dictation.testing, |b| b.opacity(0.6))
                        .child(tr!("Testen", "Test"))
                        .on_click(cx.listener(|ws, _, _, cx| ws.test_dictation(cx)))
                        .into_any_element(),
                ),
                &t,
            ));
            out.push(
                section_with(
                    tr!("Modelle", "Models"),
                    Some(tr!("Laufen offline auf diesem PC.", "Run offline on this PC.")),
                    Some(
                        button("models-folder", BtnVariant::GhostMuted, BtnSize::IconSm, cx)
                            .child(lucide("folder-open").size_4())
                            .on_click(cx.listener(|_, _, _, _| {
                                let dir = dm::models_dir();
                                let _ = std::fs::create_dir_all(&dir);
                                let _ = std::process::Command::new("explorer").arg(dir).spawn();
                            }))
                            .into_any_element(),
                    ),
                    rows,
                    &t,
                )
                .into_any_element(),
            );
        }
        if engine != "off" {
            let hold = s.dictation_hold_key();
            let mut rows = vec![
                setting_row(
                    tr!("Taste zum Sprechen", "Push-to-talk key"),
                    Some(tr!("Halten zum Sprechen, loslassen zum Einfügen.", "Hold to speak, release to insert.").into()),
                    None,
                    Some(
                        select(
                            "hold-key-p",
                            select_trigger("hold-key", None, if hold.is_empty() { tr!("Keine (nur Mikrofon-Knopf)", "None (microphone button only)").into() } else { key_label(hold) }, rems(12.), cx),
                            rems(12.),
                            crate::dictation::HOLD_KEYS
                                .iter()
                                .map(|k| SelectOption::new(*k, if k.is_empty() { tr!("Keine (nur Mikrofon-Knopf)", "None (microphone button only)").to_string() } else { key_label(k) }))
                                .collect(),
                            hold,
                            |ws, v, cx| ws.set_setting("/dictation/holdKey", json!(v), cx),
                            cx,
                        )
                        .into_any_element(),
                    ),
                    &t,
                ),
                setting_row(
                    tr!("Nach dem Diktieren automatisch ausformulieren", "Write up automatically after dictation"),
                    None,
                    None,
                    Some({
                        let on = s.dictation_auto_formulate();
                        switch("auto-formulate", on, cx).on_click(cx.listener(move |ws, _, _, cx| ws.set_setting("/dictation/autoFormulate", json!(!on), cx))).into_any_element()
                    }),
                    &t,
                ),
            ];
            if !s.global_hotkey().is_empty() {
                let label = s.global_hotkey().replace("Shift", tr!("Umschalt", "Shift")).replace("Control", "Ctrl").replace("Ctrl", tr!("Strg", "Ctrl"));
                rows.push(setting_row(
                    tr!("Schnellerfassung", "Quick capture"),
                    None,
                    None,
                    Some(
                        div()
                            .flex()
                            .h_5()
                            .items_center()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(t.border)
                            .bg(t.background)
                            .px_1()
                            .text_size(rems(0.6875))
                            .medium()
                            .text_color(t.muted_foreground)
                            .child(label)
                            .into_any_element(),
                    ),
                    &t,
                ));
            }
            out.push(section(tr!("Bedienung", "Controls"), rows, &t).into_any_element());
        }
        out
    }

    /// AppModal / SettingsDialog sizing for the current window (CSS media queries use 16px rem: sm 640, lg 1024).
    pub fn settings_frame(&self) -> SettingsFrame {
        let (vw, vh) = self.viewport;
        let rem = self.rem_px;
        // max-sm: full window, no frame; sm: p-6 with the caption bar kept free; lg: p-10
        let (pad_x, pad_top, pad_bottom) = if vw < 640. {
            // max-sm: the modal fills the window below the caption buttons (--app-modal-top-inset)
            (0., 40., 0.)
        } else if vw < 1024. {
            (1.5 * rem, (1.5 * rem).max(40.), 1.5 * rem)
        } else {
            (2.5 * rem, 2.5 * rem, 2.5 * rem)
        };
        let modal_w = (vw - 2. * pad_x).min(80. * rem);
        let modal_h = (vh - pad_top - pad_bottom).min(60. * rem);
        // nav w-60, max-[759px]:w-12
        let nav_w = if vw < 760. { 3. * rem } else { 15. * rem };
        // WorkspacePageContainer: max-w-4xl, px-5 sm:px-6
        let page_px = if vw < 640. { 1.25 * rem } else { 1.5 * rem };
        let content_w = (modal_w - nav_w - 2. - 2. * page_px).min(56. * rem - 2. * page_px).max(0.);
        SettingsFrame { pad_x, pad_top, pad_bottom, modal_w, modal_h, nav_w, page_px, content_w, framed: vw >= 640. }
    }

    pub fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let tab = self.settings_tab;
        let label = nav().iter().find(|n| n.0 == tab).map(|n| n.1).unwrap_or("");
        let hover = t.sidebar_row_hover;
        let f = self.settings_frame();
        let radius = if f.framed { px(17.) } else { px(0.) };
        // The page behind is blurred in Electron; GPUI has no backdrop blur, so the dim layer is nearly opaque.
        let backdrop = over(a(rgb(0x000000).into(), if t.dark { 0.5 } else { 0.08 }), t.background);
        div()
            .id("settings-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .pl(px(f.pad_x))
            .pr(px(f.pad_x))
            .pt(px(f.pad_top))
            .pb(px(f.pad_bottom))
            .bg(a(backdrop, 0.94))
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("settings-modal")
                    .relative()
                    .flex()
                    .w(px(f.modal_w))
                    .h(px(f.modal_h))
                    .min_h_0()
                    .overflow_hidden()
                    .rounded(radius)
                    .map(|d| if f.framed { d.border_1() } else { d.border_t_1() })
                    .border_color(modal_border(&t))
                    .bg(t.background)
                    .text_color(t.foreground)
                    .shadow(modal_shadow(&t))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            // max-[759px]:w-12 – icons only on narrow windows
                            .w(px(f.nav_w))
                            .flex_shrink_0()
                            // the modal clips to a rectangle in GPUI: the nav panel rounds its own outer corners
                            // (modal radius minus the 1px border)
                            .rounded_tl(radius - px(1.))
                            .rounded_bl(radius - px(1.))
                            .border_r_1()
                            .border_color(t.border)
                            .bg(t.sidebar)
                            .text_color(t.sidebar_foreground)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .p_2()
                                    .when(!self.narrow, |d| d.child(self.settings_search_field(cx)))
                                    .child({
                                        let matches = nav_matches(&self.settings_search.query);
                                        let grouped = !self.narrow && self.settings_search.query.trim().is_empty();
                                        let item = |id: &SettingsTab, label: &&'static str, icon: &&'static str, cx: &mut Context<Self>| {
                                        let active = *id == tab;
                                        let target = *id;
                                        div()
                                            .id(SharedString::from(format!("settings-nav-{label}")))
                                            .flex()
                                            .h_8()
                                            .w_full()
                                            .cursor_pointer()
                                            .items_center()
                                            .gap_2p5()
                                            .rounded_control()
                                            .px(r(0.625))
                                            .t_sm()
                                            .border_1()
                                            .border_color(transparent_black())
                                            .map(|d| if active { d.bg(t.card).border_color(t.border).shadow(plate_shadow(&t)).text_color(t.sidebar_foreground) } else { d.text_color(t.sidebar_muted_foreground).hover(move |s| s.bg(hover)) })
                                            .when(self.narrow, |d| d.justify_center().px_0())
                                            .child(lucide(icon).size_4().flex_shrink_0())
                                            .when(!self.narrow, |d| d.child(div().flex_1().truncate().child(*label)))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.settings_tab = target;
                                                this.settings_search.scroll.set_offset(point(px(0.), px(0.)));
                                                cx.notify();
                                            }))
                                        };
                                        let mut col = div().flex().flex_col().gap_0p5();
                                        for (gi, (group, tabs)) in nav_groups().iter().enumerate() {
                                            if grouped {
                                                col = col.child(div().px(r(0.625)).when(gi > 0, |d| d.pt_3()).pb_1().child(caps(group, &t)));
                                            }
                                            for tab_id in tabs.iter() {
                                                if let Some((id, label, icon)) = nav().iter().find(|n| n.0 == *tab_id).filter(|n| self.narrow || matches.contains(&n.0)) {
                                                    col = col.child(item(id, label, icon, cx));
                                                }
                                            }
                                        }
                                        col
                                    })
                                    .when(!self.narrow, |d| d.children(self.settings_search_results(cx))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .min_h_0()
                            .flex_1()
                            // no breadcrumb bar (user, 2026-12-08): the close button floats in the corner and the page's
                            // own title is its first line
                            .relative()
                            .child(
                                div().absolute().top(px(10.)).right(px(10.)).flex().items_center().gap_2().child(kbd("Esc", &t)).child(
                                    button("settings-close", BtnVariant::GhostMuted, BtnSize::IconSm, cx).child(lucide("x").size_4()).on_click(cx.listener(|this, _, _, cx| {
                                        this.settings_open = false;
                                        cx.notify();
                                    })),
                                ),
                            )
                            .when(tab == SettingsTab::Usage, |d| d.child(self.usage_page(cx)))
                            .when(tab != SettingsTab::Usage, |d| d.child({
                                // the sections are the scroll container's own children, so a search can scroll one to the top
                                self.settings_search.begin_page();
                                set_row_width(f.content_w, self.rem_px);
                                let mut page = self.settings_page(tab, cx);
                                self.settings_search.end_page();
                                page.insert(0, div().pr(px(80.)).flex().min_h(px(28.)).items_center().text_color(t.foreground).child(page_heading(label)).into_any_element());
                                div()
                                    .id("settings-scroll")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.settings_search.scroll)
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_6()
                                    .px(px(f.page_px))
                                    .pt(px(14.))
                                    .pb_12()
                                    .children(page.into_iter().enumerate().map(|(i, el)| {
                                        // sections glide in one after another (40ms apart)
                                        let delay = (i as f32 * 0.16).min(0.6);
                                        div().w_full().max_w(rems(56.)).flex_shrink_0().child(el).with_animation(
                                            SharedString::from(format!("settings-tab-{tab:?}-{i}")),
                                            Animation::new(crate::ui::anim_ms(260)).with_easing(ease_out_quint()),
                                            move |el, d| {
                                                let d = ((d - delay) / (1. - delay)).clamp(0., 1.);
                                                el.opacity(d).relative().top(px(12. * (1. - d)))
                                            },
                                        )
                                    }))
                            })),
                    )
                // AppModal: opacity + scale .985 → 1 over 150ms ease-out (GPUI has no transform on divs, so the
                // modal grows from 98.5% of its size)
                .with_animation("settings-open", Animation::new(crate::ui::anim_ms(150)).with_easing(ease_out_quint()), move |el, d| {
                    let k = 0.985 + 0.015 * d;
                    el.opacity(d).w(px(f.modal_w * k)).h(px(f.modal_h * k))
                }),
            )
    }

    fn settings_page(&self, tab: SettingsTab, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        match tab {
            SettingsTab::General => {
                let s = &self.settings;
                let active = s.active_provider().to_string();
                let label_of = |id: &str| match id {
                    "codex" => "Codex".to_string(),
                    "gateway" => mindpalace_core::run_ai::provider_label(s, id),
                    "local" => {
                        let n = s.local_display_name();
                        if n.is_empty() { tr!("Lokales Modell", "Local model").into() } else { n }
                    }
                    _ => "Claude Code".into(),
                };
                let fallback = s.fallback_provider().filter(|f| *f != active);
                let model_label = if active == "local" {
                    let m = s.local_model();
                    if m.is_empty() { tr!("Automatisch (erstes Modell)", "Automatic (first model)").to_string() } else { m.to_string() }
                } else if active == "gateway" {
                    let set = s.str_value("/providers/gateway/model");
                    self.team_model_options().into_iter().find(|o| o.value == set).map(|o| o.label).unwrap_or_default()
                } else {
                    let p = s.provider(&active);
                    match (active.as_str(), p.model_quick.as_str(), p.model_default.as_str()) {
                        ("claude", "haiku", "sonnet") | ("codex", "", "") => tr!("Automatisch (empfohlen)", "Auto (recommended)").into(),
                        ("claude", q, d) if q == d && !q.is_empty() => format!("{}{}", &q[..1].to_uppercase(), &q[1..]),
                        _ => trf!("Eigenes Modell ({})", "Custom model ({})", if p.model_default.is_empty() { p.model_quick } else { p.model_default }),
                    }
                };
                let mut ki = vec![
                    setting_row(
                        tr!("Anbieter", "Provider"),
                        None,
                        None,
                        Some({
                            let opts = self
                                .provider_ids()
                                .into_iter()
                                .map(|id| {
                                    let st = s.clone();
                                    SelectOption::new(id, label_of(id)).icon(move || provider_icon_for(id, &st))
                                })
                                .collect();
                            select("set-provider", select_trigger("set-provider-t", Some(provider_icon_for(&active, s)), label_of(&active), rems(12.), cx), rems(12.), opts, &active, |ws, v, cx| {
                                ws.set_setting("/activeProvider", json!(v), cx);
                                ws.set_setting("/fallbackModel", json!(""), cx);
                            }, cx)
                            .into_any_element()
                        }),
                        &t,
                    ),
                    setting_row(
                        tr!("Modell", "Model"),
                        Some(if active == "local" {
                            trf!("Die Modelle meldet der Server unter {}.", "The models are reported by the server at {}.", if s.local_base_url().is_empty() { tr!("der Server-URL", "the server URL") } else { s.local_base_url() })
                        } else if active == "gateway" {
                            tr!("Die Modelle legt der Admin deines Teams fest.", "The models are set by your team's admin.").into()
                        } else {
                            tr!("„Automatisch“ nimmt ein schnelles Modell fürs Ausformulieren und ein stärkeres fürs Zusammenfassen.", "“Automatic” uses a fast model for writing up notes and a stronger one for summaries.").into()
                        }),
                        None,
                        Some({
                            let (opts, current): (Vec<SelectOption>, String) = match active.as_str() {
                                "local" => (
                                    std::iter::once(SelectOption::new("", tr!("Automatisch (erstes Modell)", "Automatic (first model)")))
                                        .chain(self.local_caps.iter().map(|c| SelectOption::new(c.id.clone(), c.id.clone())))
                                        .collect(),
                                    s.local_model().to_string(),
                                ),
                                "gateway" => (self.team_model_options(), s.str_value("/providers/gateway/model").to_string()),
                                "codex" => (
                                    vec![
                                        SelectOption::new("auto", tr!("Automatisch (empfohlen)", "Auto (recommended)")),
                                        SelectOption::new("gpt-5.4-mini", tr!("GPT-5.4 mini (schnell)", "GPT-5.4 mini (fast)")),
                                        SelectOption::new("gpt-5.5", tr!("GPT-5.5 (gründlich)", "GPT-5.5 (thorough)")),
                                    ],
                                    { let p = s.provider("codex"); if p.model_quick.is_empty() && p.model_default.is_empty() { "auto".into() } else { p.model_default } },
                                ),
                                _ => (
                                    vec![
                                        SelectOption::new("auto", tr!("Automatisch (empfohlen)", "Auto (recommended)")),
                                        SelectOption::new("haiku", tr!("Haiku (schnell)", "Haiku (fast)")),
                                        SelectOption::new("sonnet", tr!("Sonnet (ausgewogen)", "Sonnet (balanced)")),
                                        SelectOption::new("opus", tr!("Opus (gründlich)", "Opus (thorough)")),
                                    ],
                                    { let p = s.provider("claude"); if p.model_quick == "haiku" && p.model_default == "sonnet" { "auto".into() } else { p.model_default } },
                                ),
                            };
                            let prov = active.clone();
                            select("set-model", select_trigger("set-model-t", None, model_label, rems(12.), cx), rems(12.), opts, &current, move |ws, v, cx| match prov.as_str() {
                                "local" => ws.set_setting("/providers/local/model", json!(v), cx),
                                "gateway" => ws.set_setting("/providers/gateway/model", json!(v), cx),
                                "claude" => {
                                    let (q, d) = if v == "auto" { ("haiku", "sonnet") } else { (v, v) };
                                    ws.set_setting("/providers/claude/modelQuick", json!(q), cx);
                                    ws.set_setting("/providers/claude/modelDefault", json!(d), cx);
                                }
                                _ => {
                                    let (q, d) = if v == "auto" { ("", "") } else { (v, v) };
                                    ws.set_setting("/providers/codex/modelQuick", json!(q), cx);
                                    ws.set_setting("/providers/codex/modelDefault", json!(d), cx);
                                }
                            }, cx)
                            .into_any_element()
                        }),
                        &t,
                    ),
                    setting_row(
                        tr!("Ausweichen auf", "Fall back to"),
                        Some(trf!("Ist {} nicht erreichbar oder schlägt fehl, antwortet dieser Anbieter.", "Steps in when {} is unreachable or returns an error.", label_of(&active))),
                        None,
                        Some({
                            let mut opts = vec![SelectOption::new("none", tr!("Nicht ausweichen", "Don't fall back"))];
                            for id in self.provider_ids().into_iter().filter(|id| *id != active) {
                                let st = s.clone();
                                let disabled = if s.provider(id).enabled { "" } else { tr!(" (deaktiviert)", " (turned off)") };
                                opts.push(SelectOption::new(id, format!("{}{disabled}", label_of(id))).icon(move || provider_icon_for(id, &st)));
                            }
                            select(
                                "set-fallback",
                                select_trigger(
                                    "set-fallback-t",
                                    fallback.as_deref().map(|f| provider_icon_for(f, s)),
                                    fallback.as_deref().map(label_of).unwrap_or_else(|| tr!("Nicht ausweichen", "Don't fall back").into()),
                                    rems(12.),
                                    cx,
                                ),
                                rems(12.),
                                opts,
                                fallback.as_deref().unwrap_or("none"),
                                |ws, v, cx| {
                                    ws.set_setting("/fallbackProvider", if v == "none" { serde_json::Value::Null } else { json!(v) }, cx);
                                    ws.set_setting("/fallbackModel", json!(""), cx);
                                },
                                cx,
                            )
                            .into_any_element()
                        }),
                        &t,
                    ),
                ];
                if let Some(f) = fallback.as_deref() {
                    let opts = self.fallback_model_options(f);
                    let current = s.fallback_model().to_string();
                    let label = opts.iter().find(|o| o.value == current).map(|o| o.label.clone()).unwrap_or_else(|| current.clone());
                    ki.push(setting_row(
                        tr!("Ausweichmodell", "Fallback model"),
                        None,
                        None,
                        Some(
                            select("set-fallback-model", select_trigger("set-fallback-model-t", None, label, rems(16.), cx), rems(16.), opts, &current, |ws, v, cx| {
                                ws.set_setting("/fallbackModel", json!(v), cx)
                            }, cx)
                            .into_any_element(),
                        ),
                        &t,
                    ));
                }
                let dir = s.data_dir().map(|d| d.display().to_string()).unwrap_or_default();
                let mirror = s.markdown_mirror();
                vec![
                    section(tr!("KI", "AI"), ki, &t).into_any_element(),
                    section(tr!("Integrationen", "Integrations"), self.integration_rows(cx), &t).into_any_element(),
                    section(
                        tr!("Speicherort", "Storage"),
                        vec![
                            setting_row(
                                tr!("Datenordner", "Data folder"),
                                None,
                                Some(div().mono().child(dir).into_any_element()),
                                Some(
                                    div()
                                        .flex()
                                        .gap_2()
                                        .child(button("open-dir", BtnVariant::Ghost, BtnSize::Default, cx).h_7().child(tr!("Öffnen", "Open")).on_click(cx.listener(|ws, _, _, _| {
                                            if let Some(d) = ws.settings.data_dir() {
                                                let _ = std::process::Command::new("explorer").arg(d).spawn();
                                            }
                                        })))
                                        .child(button("change-dir", BtnVariant::Outline, BtnSize::Default, cx).h_7().child(tr!("Ändern …", "Change …")).on_click(cx.listener(|ws, _, _, cx| ws.change_data_dir(cx))))
                                        .into_any_element(),
                                ),
                                &t,
                            ),
                            setting_row(
                                tr!("Markdown-Kopie", "Markdown copy"),
                                None,
                                None,
                                Some(switch("md-mirror", mirror, cx).on_click(cx.listener(move |ws, _, _, cx| ws.set_setting("/markdownMirror", json!(!mirror), cx))).into_any_element()),
                                &t,
                            ),
                        ],
                        &t,
                    )
                    .into_any_element(),
                ]
            }
            SettingsTab::Appearance => self.appearance_page(cx),
            SettingsTab::Dictation => self.dictation_page(cx),
            SettingsTab::Devices => self.devices_page(cx),
            SettingsTab::Providers => self.providers_page(cx),
            SettingsTab::Updates => {
                let s = &self.settings;
                vec![crate::updater_ui::about_plate(self.logo.clone(), cx), section(
                    tr!("Aktualisierung", "Updates"),
                    vec![
                        setting_row(
                            "Updates",
                            // updater wiring (updater_ui.rs): status line and the button for the current state
                            Some(crate::updater_ui::status_text(cx)),
                            None,
                            crate::updater_ui::action(cx).map(|(label, act)| {
                                button("check-updates", BtnVariant::Outline, BtnSize::Default, cx).h_7().child(label).on_click(move |_, _, cx| act(cx)).into_any_element()
                            }),
                            &t,
                        ),
                        if let Some(notes) = crate::updater_ui::notes(cx) {
                            setting_row(tr!("Neu in dieser Version", "New in this version"), Some(notes), None, None, &t)
                        } else {
                            div().into_any_element()
                        },
                        setting_row(
                            tr!("Update-Kanal", "Update channel"),
                            None,
                            None,
                            Some(
                                select(
                                    "update-channel",
                                    select_trigger("update-channel-t", None, if s.update_channel() == "beta" { "Beta".into() } else { tr!("Stabil", "Stable").into() }, rems(10.), cx), rems(10.),
                                    vec![SelectOption::new("latest", tr!("Stabil", "Stable")), SelectOption::new("beta", "Beta")],
                                    s.update_channel(),
                                    |ws, v, cx| ws.set_setting("/updateChannel", json!(v), cx),
                                    cx,
                                )
                                .into_any_element(),
                            ),
                            &t,
                        ),
                        {
                            let on = s.auto_check_updates();
                            setting_row(
                                tr!("Automatisch prüfen", "Check automatically"),
                                Some(tr!("Beim Start und alle 4 Stunden.", "At startup and every 4 hours.").into()),
                                None,
                                Some(switch("auto-updates", on, cx).on_click(cx.listener(move |ws, _, _, cx| ws.set_setting("/autoCheckUpdates", json!(!on), cx))).into_any_element()),
                                &t,
                            )
                        },
                    ],
                    &t,
                )
                .into_any_element()]
            }
            SettingsTab::Notifications => {
                let s = &self.settings;
                let now = mindpalace_core::time::now_ms();
                let time = s.default_reminder_time();
                let time_label = if time.is_empty() { tr!("Aus", "Off").to_string() } else { trf!("{} Uhr am Fälligkeitstag", "At {} on the due date", time.trim_start_matches('0')) };
                let menu: Vec<String> = mindpalace_core::reminders::snooze_options(now).into_iter().map(|(l, _)| l).collect();
                let mut upcoming: Vec<&mindpalace_core::model::Entry> =
                    self.data.entries.iter().filter(|e| e.remind_at.is_some_and(|r| r > now) && !e.archived && !(e.is_task() && e.done)).collect();
                upcoming.sort_by_key(|e| e.remind_at);
                let planned_title = if upcoming.is_empty() {
                    tr!("Keine Erinnerungen geplant", "No reminders scheduled").to_string()
                } else {
                    format!("{} {}", upcoming.len(), if upcoming.len() == 1 { tr!("Erinnerung", "reminder") } else { tr!("Erinnerungen", "reminders") })
                };
                let planned_status = (!upcoming.is_empty()).then(|| {
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .children(upcoming.iter().take(5).map(|e| {
                            div()
                                .flex()
                                .min_w_0()
                                .gap_2()
                                .child(div().flex_shrink_0().text_color(a(t.foreground, 0.7)).child(mindpalace_core::reminders::format_reminder(e.remind_at.unwrap_or(0), now)))
                                .child(div().truncate().child(e.title.clone()))
                        }))
                        .into_any_element()
                });
                vec![
                    section(
                        tr!("Erinnerungen", "Reminders"),
                        vec![
                            setting_row(
                                tr!("Benachrichtigungen", "Notifications"),
                                None,
                                None,
                                Some({
                                    let on = s.notifications_enabled();
                                    switch("notif-enabled", on, cx).on_click(cx.listener(move |ws, _, _, cx| ws.set_setting("/notifications/enabled", json!(!on), cx))).into_any_element()
                                }),
                                &t,
                            ),
                            setting_row(
                                tr!("Standard-Erinnerung", "Default reminder"),
                                None,
                                None,
                                Some({
                                    let mut times: Vec<String> = ["07:00", "08:00", "09:00", "10:00", "12:00", "14:00", "17:00"].map(String::from).to_vec();
                                    if !time.is_empty() && !times.iter().any(|x| x == time) {
                                        times.push(time.to_string());
                                        times.sort();
                                    }
                                    let opts = std::iter::once(SelectOption::new("", tr!("Aus", "Off")))
                                        .chain(times.into_iter().map(|x| {
                                            let l = trf!("{} Uhr am Fälligkeitstag", "At {} on the due date", x.trim_start_matches('0'));
                                            SelectOption::new(x, l)
                                        }))
                                        .collect();
                                    select("default-reminder", select_trigger("default-reminder-t", None, time_label, rems(14.), cx), rems(14.), opts, time, |ws, v, cx| {
                                        ws.set_setting("/notifications/defaultReminderTime", json!(v), cx)
                                    }, cx)
                                    .into_any_element()
                                }),
                                &t,
                            ),
                            setting_row(
                                tr!("Test-Benachrichtigung", "Test notification"),
                                None,
                                None,
                                Some(button("notif-test", BtnVariant::Outline, BtnSize::Default, cx).h_7().child(tr!("Testen", "Test")).on_click(cx.listener(|ws, _, _, cx| ws.test_notification(cx))).into_any_element()),
                                &t,
                            ),
                        ],
                        &t,
                    )
                    .into_any_element(),
                    section(
                        tr!("Später-Optionen", "Snooze options"),
                        vec![
                            setting_row(
                                tr!("Im Erinnerungsmenü", "In the reminder menu"),
                                None,
                                Some(div().child(trf!("Menü jetzt: {}, Benutzerdefiniert …", "Currently: {}, Custom …", menu.join(", "))).into_any_element()),
                                None,
                                &t,
                            ),
                            setting_row(
                                tr!("In der Benachrichtigung", "In the notification"),
                                Some(tr!("„Später“ in der Windows-Benachrichtigung bietet eine kürzere Auswahl.", "“Later” in the Windows notification offers a shorter list.").into()),
                                Some(div().child(mindpalace_core::reminders::notification_snooze().join(", ")).into_any_element()),
                                None,
                                &t,
                            ),
                        ],
                        &t,
                    )
                    .into_any_element(),
                    section(
                        tr!("Geplant", "Scheduled"),
                        vec![setting_row(
                            planned_title,
                            upcoming.is_empty().then(|| tr!("Setze eine Erinnerung über das Menü eines Eintrags oder gib einer Aufgabe ein Fälligkeitsdatum.", "Set a reminder from an entry's menu or give a task a due date.").to_string()),
                            planned_status,
                            None,
                            &t,
                        )],
                        &t,
                    )
                    .into_any_element(),
                ]
            }
            _ => vec![div().t_sm().text_color(t.muted_foreground).child(tr!("Diese Seite folgt.", "Coming soon.")).into_any_element()],
        }
    }
}
