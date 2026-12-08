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
    Updates,
}

const NAV: [(SettingsTab, &str, &str); 7] = [
    (SettingsTab::General, "Allgemein", "settings-2"),
    (SettingsTab::Appearance, "Darstellung", "palette"),
    (SettingsTab::Providers, "Provider", "bot"),
    (SettingsTab::Usage, "Nutzung", "chart-column"),
    (SettingsTab::Dictation, "Diktieren", "mic"),
    (SettingsTab::Notifications, "Benachrichtigungen", "bell"),
    (SettingsTab::Updates, "Über & Updates", "info"),
];

/// SettingsSection: title row + grouped card with hairline-divided rows.
pub fn section(title: &str, rows: Vec<AnyElement>, t: &crate::theme::Tokens) -> Div {
    section_with(title, None, None, rows, t)
}

/// SettingsSection with a description under the title and an action at the right of the title row.
pub fn section_with(title: &str, description: Option<&str>, action: Option<AnyElement>, rows: Vec<AnyElement>, t: &crate::theme::Tokens) -> Div {
    let mut card = div()
        .flex()
        .flex_col()
        .rounded_xl()
        .border_1()
        .border_color(a(t.border, 0.6))
        .bg(over(a(t.card, 0.4), t.background))
        .shadow_xs5();
    for (i, r) in rows.into_iter().enumerate() {
        card = card.child(div().when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.5))).child(r));
    }
    div()
        .flex()
        .flex_col()
        .gap_2p5()
        .child(
            div()
                .flex()
                .flex_wrap()
                .min_h_7()
                .items_start()
                .justify_between()
                .gap_x_4()
                .gap_y_1()
                .px_4()
                .child(div().flex().min_h_7().items_center().t_base().semibold().text_color(t.foreground).child(title.to_string()))
                .when_some(action, |d, a| d.child(div().flex().min_h_7().min_w_7().items_center().justify_end().child(a)))
                .when_some(description, |d, s| d.child(div().w_full().t_xs().text_color(t.muted_foreground).child(s.to_string()))),
        )
        .child(card)
}

/// SettingsRow: title, description, optional status line, control on the right.
pub fn setting_row(title: impl IntoElement, description: Option<String>, status: Option<AnyElement>, control: Option<AnyElement>, t: &crate::theme::Tokens) -> AnyElement {
    div()
        .px_4()
        .py_3()
        .flex()
        .items_center()
        .gap_8()
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().flex().min_h_5().items_center().gap_1p5().t_sm().medium().text_color(t.foreground).child(title))
                .when_some(description, |d, s| d.child(div().max_w(rems(42.)).t_xs().line_height(rems(1.125)).text_color(t.muted_foreground).child(s)))
                .when_some(status, |d, s| d.child(div().pt_0p5().t_xs().text_color(t.muted_foreground).child(s))),
        )
        .when_some(control, |d, c| d.child(div().flex().flex_shrink_0().min_w_0().items_center().justify_end().gap_2().child(c)))
        .into_any_element()
}

/// SimpleSelect trigger (db/select.tsx default variant): value with optional icon and a chevron.
pub fn select_trigger(id: impl Into<ElementId>, icon: Option<gpui_kit::component::Icon>, label: String, width: Rems, cx: &App) -> Stateful<Div> {
    let t = cx.tokens();
    let hover = if t.dark { a(t.input, 0.64) } else { t.background };
    div()
        .id(id)
        .flex()
        .h_8()
        .w(width)
        .min_w(rems(10.))
        .flex_shrink_0()
        .cursor_pointer()
        .items_center()
        .justify_between()
        .gap_2()
        .px(r(0.75) - px(1.))
        .rounded_lg()
        .border_1()
        .border_color(t.input)
        .bg(if t.dark { a(t.input, 0.32) } else { t.background })
        .shadow_xs5()
        .t_sm()
        .text_color(t.foreground)
        .hover(move |s| s.bg(hover))
        .child(
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_2()
                .when_some(icon, |d, i| d.child(i.size(px(14.)).flex_shrink_0()))
                .child(div().min_w_0().truncate().child(label)),
        )
        .child(lucide("chevron-down").size_4().flex_shrink_0().text_color(a(t.muted_foreground, 0.8)))
}

/// db/switch.tsx (default size: thumb 1rem).
pub fn switch(id: impl Into<ElementId>, checked: bool, cx: &App) -> Stateful<Div> {
    let t = cx.tokens();
    let thumb = r(1.);
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .h(thumb + px(2.))
        .w(thumb * 2. - px(2.))
        .cursor_pointer()
        .items_center()
        .rounded_full()
        .p(px(2.))
        .bg(if checked { t.primary } else { t.input })
        .child(
            div()
                .size(thumb - px(2.))
                .rounded_full()
                .bg(if t.dark && !checked { t.muted_foreground } else { t.background })
                .shadow(vec![BoxShadow { color: hsla(0., 0., 0., 0.05), offset: point(px(0.), px(1.)), blur_radius: px(3.), spread_radius: px(0.), inset: false }])
                .when(checked, |d| d.ml(thumb - px(4.))),
        )
}

impl Workspace {
    fn dictation_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use mindpalace_core::speech_models::{catalog, key_label};
        let t = cx.tokens().clone();
        let s = &self.settings;
        let engine = s.dictation_engine();
        let language = s.dictation_language();
        let active = s.dictation_local_model();
        let engine_label = match engine {
            "off" => "Aus",
            "server" => "Server (OpenAI-kompatibel)",
            _ => "Lokal (eingebaut)",
        };
        let engine_desc = match engine {
            "server" => "Ein Server mit OpenAI-kompatibler Schnittstelle, z. B. vLLM mit Cohere Transcribe auf der DGX Spark.",
            "local" => "Eingebaut: transkribiert wie Hex komplett lokal auf diesem PC, ohne Server und ohne zusätzliche App.",
            _ => "Aus: Das Mikrofon wird im Eingabefeld nicht angezeigt.",
        };
        let lang_label = match language {
            "en" => "Englisch",
            "auto" => "Automatisch erkennen",
            _ => "Deutsch",
        };
        let mut out = vec![section_with(
            "Diktieren",
            Some("Taste halten, sprechen, loslassen – der Text erscheint an der Cursorposition im Eingabefeld."),
            None,
            vec![
                setting_row(
                    "Spracherkennung",
                    Some(engine_desc.into()),
                    None,
                    Some(
                        select(
                            "dict-engine",
                            select_trigger("dict-engine-t", None, engine_label.into(), rems(14.), cx), rems(14.),
                            vec![SelectOption::new("off", "Aus"), SelectOption::new("server", "Server (OpenAI-kompatibel)"), SelectOption::new("local", "Lokal (eingebaut)")],
                            engine,
                            |ws, v, cx| ws.set_setting("/dictation/engine", json!(v), cx),
                            cx,
                        )
                        .into_any_element(),
                    ),
                    &t,
                ),
                setting_row(
                    "Sprache",
                    None,
                    None,
                    Some(
                        select(
                            "dict-lang",
                            select_trigger("dict-lang-t", None, lang_label.into(), rems(14.), cx), rems(14.),
                            vec![SelectOption::new("de", "Deutsch"), SelectOption::new("en", "Englisch"), SelectOption::new("auto", "Automatisch erkennen")],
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
                return Some(div().t_xs().text_color(t.muted_foreground).child("Teste …").into_any_element());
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
                        setting_row("Adresse", Some("Basis-URL der API, meist mit /v1 am Ende. Mindpalace sendet an …/audio/transcriptions.".into()), None, Some(field(&d.server_url, &t)), &t),
                        setting_row("Modell", Some("Name, unter dem der Server das Modell anbietet.".into()), None, Some(field(&d.server_model, &t)), &t),
                        setting_row("API-Schlüssel", Some("Nur nötig, wenn der Server einen verlangt.".into()), None, Some(field(&d.server_key, &t)), &t),
                        setting_row(
                            "Verbindung testen",
                            Some("Schickt eine kurze, stille Testaufnahme.".into()),
                            status,
                            Some(
                                button("test-server", BtnVariant::Outline, BtnSize::Default, cx)
                                    .h_7()
                                    .when(d.testing, |b| b.opacity(0.6))
                                    .child("Verbindung testen")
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
                    let success_bg = over(a(t.success, if t.dark { 0.16 } else { 0.08 }), t.background);
                    let title = div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(m.name.clone())
                        .when(is_active, |d| d.child(div().flex().h_5().items_center().rounded_sm().px_1().t_xs().medium().bg(success_bg).text_color(t.success_foreground).child("Aktiv")));
                    let mut desc = format!("{}{}", m.note.as_deref().map(|n| format!("{n} ")).unwrap_or_default(), m.facts());
                    let status: Option<AnyElement> = progress.as_ref().and_then(|p| match p.state {
                        ProgressState::Error => Some(div().t_xs().text_color(t.destructive_foreground).child(p.message.clone().unwrap_or_default()).into_any_element()),
                        ProgressState::Downloading | ProgressState::Verifying => p.message.clone().map(|msg| div().t_xs().text_color(t.muted_foreground).child(msg).into_any_element()),
                        _ => None,
                    });
                    let id = m.id.clone();
                    let control = if running {
                        let p = progress.clone().expect("running");
                        let frac = if p.total > 0 { p.received as f32 / p.total as f32 } else { 0. };
                        let label = if p.state == ProgressState::Verifying { "Prüfe …".to_string() } else { format!("{} %", (frac * 100.).floor()) };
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
                                        .child("Verwenden")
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
                            desc = format!("{desc}, teilweise geladen");
                        }
                        button(("load-model", i), BtnVariant::Outline, BtnSize::Default, cx)
                            .h_7()
                            .child(lucide("download").size_4())
                            .child(if partial { "Fortsetzen" } else { "Laden" })
                            .on_click(cx.listener(move |ws, _, _, cx| ws.download_model(&id, cx)))
                            .into_any_element()
                    };
                    setting_row(title, Some(desc), status, Some(control), &t)
                })
                .collect();
            if hidden > 0 {
                rows.push(setting_row(
                    if show_all { "Alle Modelle werden angezeigt".to_string() } else { format!("{hidden} weitere Modelle für andere Sprachen") },
                    None,
                    None,
                    Some(
                        button("show-all-models", BtnVariant::GhostMuted, BtnSize::Default, cx)
                            .h_7()
                            .child(if show_all { "Weniger" } else { "Alle anzeigen" })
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
                "Testen",
                Some("Lädt das gewählte Modell in den Speicher und transkribiert eine kurze, stille Testaufnahme.".into()),
                status,
                Some(
                    button("test-dictation", BtnVariant::Outline, BtnSize::Default, cx)
                        .h_7()
                        .when(self.dictation.testing, |b| b.opacity(0.6))
                        .child("Testen")
                        .on_click(cx.listener(|ws, _, _, cx| ws.test_dictation(cx)))
                        .into_any_element(),
                ),
                &t,
            ));
            out.push(
                section_with(
                    "Modelle",
                    Some("Dieselben Modelle wie in Hex. Sie werden einmal von Hugging Face geladen, geprüft und laufen danach komplett offline auf diesem PC."),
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
                    "Taste zum Sprechen",
                    Some("Halten zum Sprechen, loslassen zum Einfügen. Kurz tippen startet, nochmal tippen beendet. Esc verwirft.".into()),
                    None,
                    Some(
                        select(
                            "hold-key-p",
                            select_trigger("hold-key", None, if hold.is_empty() { "Keine (nur Mikrofon-Knopf)".into() } else { key_label(hold) }, rems(12.), cx),
                            rems(12.),
                            crate::dictation::HOLD_KEYS
                                .iter()
                                .map(|k| SelectOption::new(*k, if k.is_empty() { "Keine (nur Mikrofon-Knopf)".to_string() } else { key_label(k) }))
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
                    "Nach dem Diktieren automatisch ausformulieren",
                    Some("Startet „Ausformulieren“ direkt, sobald der Text da ist. In der Schnellerfassung wird dann sofort gespeichert.".into()),
                    None,
                    Some({
                        let on = s.dictation_auto_formulate();
                        switch("auto-formulate", on, cx).on_click(cx.listener(move |ws, _, _, cx| ws.set_setting("/dictation/autoFormulate", json!(!on), cx))).into_any_element()
                    }),
                    &t,
                ),
            ];
            if !s.global_hotkey().is_empty() {
                let label = s.global_hotkey().replace("Shift", "Umschalt").replace("Control", "Strg").replace("Ctrl", "Strg");
                rows.push(setting_row(
                    "Schnellerfassung",
                    Some("Öffnet überall ein kleines Eingabefenster. Taste gedrückt halten, um direkt zu diktieren.".into()),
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
            out.push(section("Bedienung", rows, &t).into_any_element());
        }
        out
    }

    pub fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let tab = self.settings_tab;
        let label = NAV.iter().find(|n| n.0 == tab).map(|n| n.1).unwrap_or("");
        let hover = t.sidebar_row_hover;
        // The page behind is blurred in Electron; GPUI has no backdrop blur, so the dim layer is nearly opaque.
        let backdrop = over(a(rgb(0x000000).into(), if t.dark { 0.45 } else { 0.05 }), t.background);
        div()
            .id("settings-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(rems(2.5))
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
                    .size_full()
                    .max_w(rems(80.))
                    .max_h(rems(60.))
                    .min_h_0()
                    .overflow_hidden()
                    .rounded_2xl()
                    .border_1()
                    .border_color(t.border)
                    .bg(t.background)
                    .text_color(t.foreground)
                    .shadow(vec![BoxShadow { color: hsla(0., 0., 0., 0.4 * 0.25), offset: point(px(0.), px(25.)), blur_radius: px(50.), spread_radius: px(-12.), inset: false }])
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            // max-[759px]:w-12 – icons only on narrow windows
                            .w(if self.narrow { rems(3.) } else { rems(15.) })
                            .flex_shrink_0()
                            .rounded_tl_2xl()
                            .rounded_bl_2xl()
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
                                    .when(!self.narrow, |d| d.child(
                                        div()
                                            .flex()
                                            .h_8()
                                            .items_center()
                                            .gap_2()
                                            .rounded_md()
                                            .px_2()
                                            .t_sm()
                                            .medium()
                                            .text_color(t.sidebar_muted_foreground)
                                            .child(lucide("search").size_4().flex_shrink_0().text_color(a(t.sidebar_muted_foreground, 0.8)))
                                            .child("Suchen"),
                                    ))
                                    .child(div().flex().flex_col().gap_1().children(NAV.iter().map(|(id, label, icon)| {
                                        let active = *id == tab;
                                        let target = *id;
                                        div()
                                            .id(SharedString::from(format!("settings-nav-{label}")))
                                            .flex()
                                            .h_8()
                                            .w_full()
                                            .cursor_pointer()
                                            .items_center()
                                            .gap_2()
                                            .rounded_control()
                                            .px(r(0.625))
                                            .t_sm()
                                            .medium()
                                            .map(|d| if active { d.bg(t.sidebar_row_active).text_color(t.sidebar_foreground) } else { d.text_color(a(t.sidebar_muted_foreground, 0.8)).hover(move |s| s.bg(hover)) })
                                            .when(self.narrow, |d| d.justify_center().px_0())
                                            .child(lucide(icon).size_4().flex_shrink_0().text_color(t.sidebar_icon))
                                            .when(!self.narrow, |d| d.child(div().truncate().child(*label)))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.settings_tab = target;
                                                cx.notify();
                                            }))
                                    }))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .min_h_0()
                            .flex_1()
                            .child(
                                div()
                                    .flex()
                                    .h_12()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_3()
                                    .border_b_1()
                                    .border_color(t.border)
                                    .pl_5()
                                    .pr_2()
                                    .child(
                                        div()
                                            .flex()
                                            .min_w_0()
                                            .items_center()
                                            .gap_1p5()
                                            .t_sm()
                                            .child(div().text_color(t.muted_foreground).child("Einstellungen"))
                                            .child(lucide("chevron-right").size_3p5().text_color(a(t.muted_foreground, 0.7)))
                                            .child(div().truncate().medium().child(label)),
                                    )
                                    .child(
                                        div().ml_auto().child(
                                            button("settings-close", BtnVariant::GhostMuted, BtnSize::IconSm, cx).child(lucide("x").size_4()).on_click(cx.listener(|this, _, _, cx| {
                                                this.settings_open = false;
                                                cx.notify();
                                            })),
                                        ),
                                    ),
                            )
                            .when(tab == SettingsTab::Usage, |d| d.child(self.usage_page(cx)))
                            .when(tab != SettingsTab::Usage, |d| d.child(
                                div().id("settings-scroll").flex_1().min_h_0().overflow_y_scroll().child(
                                    div()
                                        .mx_auto()
                                        .flex()
                                        .flex_col()
                                        .w_full()
                                        .max_w(rems(56.))
                                        .gap_8()
                                        .px_6()
                                        .pt_6()
                                        .pb_12()
                                        .children(self.settings_page(tab, cx)),
                                ),
                            )),
                    ),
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
                    "local" => {
                        let n = s.local_display_name();
                        if n.is_empty() { "Lokales Modell".into() } else { n }
                    }
                    _ => "Claude Code".into(),
                };
                let fallback = s.fallback_provider().filter(|f| *f != active);
                let model_label = if active == "local" {
                    let m = s.local_model();
                    if m.is_empty() { "Automatisch (erstes Modell)".to_string() } else { m.to_string() }
                } else {
                    let p = s.provider(&active);
                    match (active.as_str(), p.model_quick.as_str(), p.model_default.as_str()) {
                        ("claude", "haiku", "sonnet") | ("codex", "", "") => "Automatisch (empfohlen)".into(),
                        ("claude", q, d) if q == d && !q.is_empty() => format!("{}{}", &q[..1].to_uppercase(), &q[1..]),
                        _ => format!("Eigenes Modell ({})", if p.model_default.is_empty() { p.model_quick } else { p.model_default }),
                    }
                };
                let mut ki = vec![
                    setting_row(
                        "Anbieter",
                        Some("Formuliert Notizen aus, schlägt Schritte vor und fasst Themen zusammen.".into()),
                        None,
                        Some({
                            let opts = ["claude", "codex", "local"]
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
                        "Modell",
                        Some(if active == "local" {
                            format!("Die Modelle meldet der Server unter {}.", if s.local_base_url().is_empty() { "der Server-URL" } else { s.local_base_url() })
                        } else {
                            "„Automatisch“ nimmt ein schnelles Modell fürs Ausformulieren und ein stärkeres fürs Zusammenfassen.".into()
                        }),
                        None,
                        Some({
                            let (opts, current): (Vec<SelectOption>, String) = match active.as_str() {
                                "local" => (
                                    std::iter::once(SelectOption::new("", "Automatisch (erstes Modell)"))
                                        .chain(self.local_caps.iter().map(|c| SelectOption::new(c.id.clone(), c.id.clone())))
                                        .collect(),
                                    s.local_model().to_string(),
                                ),
                                "codex" => (
                                    vec![
                                        SelectOption::new("auto", "Automatisch (empfohlen)"),
                                        SelectOption::new("gpt-5.4-mini", "GPT-5.4 mini (schnell)"),
                                        SelectOption::new("gpt-5.5", "GPT-5.5 (gründlich)"),
                                    ],
                                    { let p = s.provider("codex"); if p.model_quick.is_empty() && p.model_default.is_empty() { "auto".into() } else { p.model_default } },
                                ),
                                _ => (
                                    vec![
                                        SelectOption::new("auto", "Automatisch (empfohlen)"),
                                        SelectOption::new("haiku", "Haiku (schnell)"),
                                        SelectOption::new("sonnet", "Sonnet (ausgewogen)"),
                                        SelectOption::new("opus", "Opus (gründlich)"),
                                    ],
                                    { let p = s.provider("claude"); if p.model_quick == "haiku" && p.model_default == "sonnet" { "auto".into() } else { p.model_default } },
                                ),
                            };
                            let prov = active.clone();
                            select("set-model", select_trigger("set-model-t", None, model_label, rems(12.), cx), rems(12.), opts, &current, move |ws, v, cx| match prov.as_str() {
                                "local" => ws.set_setting("/providers/local/model", json!(v), cx),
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
                        "Ausweichen auf",
                        Some(format!("Ist {} nicht erreichbar oder schlägt fehl, antwortet dieser Anbieter.", label_of(&active))),
                        None,
                        Some({
                            let mut opts = vec![SelectOption::new("none", "Nicht ausweichen")];
                            for id in ["claude", "codex", "local"].into_iter().filter(|id| *id != active) {
                                let st = s.clone();
                                let disabled = if s.provider(id).enabled { "" } else { " (deaktiviert)" };
                                opts.push(SelectOption::new(id, format!("{}{disabled}", label_of(id))).icon(move || provider_icon_for(id, &st)));
                            }
                            select(
                                "set-fallback",
                                select_trigger(
                                    "set-fallback-t",
                                    fallback.as_deref().map(|f| provider_icon_for(f, s)),
                                    fallback.as_deref().map(label_of).unwrap_or_else(|| "Nicht ausweichen".into()),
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
                    let own = if f == "local" {
                        s.local_model().to_string()
                    } else {
                        let d = s.provider(f).model_default;
                        if f == "claude" && !d.is_empty() {
                            format!("Claude {}{}", &d[..1].to_uppercase(), &d[1..])
                        } else if d.is_empty() {
                            "CLI-Standard".into()
                        } else {
                            d
                        }
                    };
                    let label = if s.fallback_model().is_empty() { format!("Eingestelltes Modell ({own})") } else { s.fallback_model().to_string() };
                    ki.push(setting_row(
                        "Ausweichmodell",
                        Some(format!("Welches Modell von {} beim Ausweichen antwortet.", label_of(f))),
                        None,
                        Some(select_trigger("set-fallback-model", None, label, rems(16.), cx).into_any_element()),
                        &t,
                    ));
                }
                let dir = s.data_dir().map(|d| d.display().to_string()).unwrap_or_default();
                let mirror = s.markdown_mirror();
                vec![
                    section("KI", ki, &t).into_any_element(),
                    section(
                        "Speicherort",
                        vec![
                            setting_row(
                                "Datenordner",
                                Some("Hier liegen deine Einträge, eine lesbare Markdown-Datei pro Thema und tägliche Sicherungen.".into()),
                                Some(div().font_family("Cascadia Mono").child(dir).into_any_element()),
                                Some(
                                    div()
                                        .flex()
                                        .gap_2()
                                        .child(button("open-dir", BtnVariant::Ghost, BtnSize::Default, cx).h_7().child("Öffnen"))
                                        .child(button("change-dir", BtnVariant::Outline, BtnSize::Default, cx).h_7().child("Ändern …"))
                                        .into_any_element(),
                                ),
                                &t,
                            ),
                            setting_row(
                                "Markdown-Kopie",
                                Some("Schreibt bei jeder Änderung eine .md-Datei pro Hauptthema in den Datenordner.".into()),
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
            SettingsTab::Providers => self.providers_page(cx),
            SettingsTab::Updates => {
                let s = &self.settings;
                vec![section(
                    "Über",
                    vec![
                        setting_row(
                            div().flex().items_center().gap_2().child("Mindpalace").child(
                                div().font_family("Cascadia Mono").t_xs().font_weight(FontWeight::NORMAL).text_color(t.muted_foreground).child(env!("CARGO_PKG_VERSION")),
                            ),
                            Some("Noch nicht geprüft".into()),
                            None,
                            Some(button("check-updates", BtnVariant::Outline, BtnSize::Default, cx).h_7().child("Nach Updates suchen").into_any_element()),
                            &t,
                        ),
                        setting_row(
                            "Update-Kanal",
                            Some("Beta enthält Vorabversionen.".into()),
                            None,
                            Some(
                                select(
                                    "update-channel",
                                    select_trigger("update-channel-t", None, if s.update_channel() == "beta" { "Beta".into() } else { "Stabil".into() }, rems(10.), cx), rems(10.),
                                    vec![SelectOption::new("latest", "Stabil"), SelectOption::new("beta", "Beta")],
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
                                "Automatisch prüfen",
                                Some("Beim Start und alle 4 Stunden.".into()),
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
                let time_label = if time.is_empty() { "Aus".to_string() } else { format!("{} Uhr am Fälligkeitstag", time.trim_start_matches('0')) };
                let menu: Vec<String> = mindpalace_core::reminders::snooze_options(now).into_iter().map(|(l, _)| l).collect();
                let mut upcoming: Vec<&mindpalace_core::model::Entry> =
                    self.data.entries.iter().filter(|e| e.remind_at.is_some_and(|r| r > now) && !e.archived && !(e.is_task() && e.done)).collect();
                upcoming.sort_by_key(|e| e.remind_at);
                let planned_title = if upcoming.is_empty() {
                    "Keine Erinnerungen geplant".to_string()
                } else {
                    format!("{} {}", upcoming.len(), if upcoming.len() == 1 { "Erinnerung" } else { "Erinnerungen" })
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
                        "Erinnerungen",
                        vec![
                            setting_row(
                                "Benachrichtigungen",
                                Some("Windows-Benachrichtigung zur Erinnerungszeit, mit „Erledigt“ und „Später“. Funktioniert, solange Mindpalace läuft – verpasste Erinnerungen kommen beim nächsten Start oder nach dem Aufwachen.".into()),
                                None,
                                Some({
                                    let on = s.notifications_enabled();
                                    switch("notif-enabled", on, cx).on_click(cx.listener(move |ws, _, _, cx| ws.set_setting("/notifications/enabled", json!(!on), cx))).into_any_element()
                                }),
                                &t,
                            ),
                            setting_row(
                                "Standard-Erinnerung",
                                Some("Neue Aufgaben mit Fälligkeitsdatum bekommen automatisch eine Erinnerung. Pro Eintrag änderbar.".into()),
                                None,
                                Some({
                                    let mut times: Vec<String> = ["07:00", "08:00", "09:00", "10:00", "12:00", "14:00", "17:00"].map(String::from).to_vec();
                                    if !time.is_empty() && !times.iter().any(|x| x == time) {
                                        times.push(time.to_string());
                                        times.sort();
                                    }
                                    let opts = std::iter::once(SelectOption::new("", "Aus"))
                                        .chain(times.into_iter().map(|x| {
                                            let l = format!("{} Uhr am Fälligkeitstag", x.trim_start_matches('0'));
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
                                "Test-Benachrichtigung",
                                Some("Zeigt eine Beispiel-Benachrichtigung. Erscheint nichts, prüfe „Benachrichtigungen“ und „Nicht stören“ in den Windows-Einstellungen.".into()),
                                None,
                                Some(button("notif-test", BtnVariant::Outline, BtnSize::Default, cx).h_7().child("Testen").into_any_element()),
                                &t,
                            ),
                        ],
                        &t,
                    )
                    .into_any_element(),
                    section(
                        "Später-Optionen",
                        vec![
                            setting_row(
                                "Im Erinnerungsmenü",
                                Some("Auswahl im Menü „Erinnerung …“ eines Eintrags, die früheste zuerst. Bereits vergangene Zeiten (z. B. „Heute 18:00“ am Abend) werden ausgeblendet.".into()),
                                Some(div().child(format!("Menü jetzt: {}, Benutzerdefiniert …", menu.join(", "))).into_any_element()),
                                None,
                                &t,
                            ),
                            setting_row(
                                "In der Benachrichtigung",
                                Some("„Später“ in der Windows-Benachrichtigung bietet eine kürzere Auswahl.".into()),
                                Some(div().child(mindpalace_core::reminders::NOTIFICATION_SNOOZE.join(", ")).into_any_element()),
                                None,
                                &t,
                            ),
                        ],
                        &t,
                    )
                    .into_any_element(),
                    section(
                        "Geplant",
                        vec![setting_row(
                            planned_title,
                            upcoming.is_empty().then(|| "Setze eine Erinnerung über das Menü eines Eintrags oder gib einer Aufgabe ein Fälligkeitsdatum.".to_string()),
                            planned_status,
                            None,
                            &t,
                        )],
                        &t,
                    )
                    .into_any_element(),
                ]
            }
            _ => vec![div().t_sm().text_color(t.muted_foreground).child("Diese Seite folgt.").into_any_element()],
        }
    }
}
