//! Settings dialog (SettingsDialog.tsx + db/settings/settingsLayout.tsx + db/AppModal.tsx).

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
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
        .child(div().flex().min_h_7().items_start().px_4().child(div().flex().min_h_7().items_center().t_base().semibold().text_color(t.foreground).child(title.to_string())))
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
                            .w(rems(15.))
                            .flex_shrink_0()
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
                                    .child(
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
                                    )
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
                                            .child(lucide(icon).size_4().flex_shrink_0().text_color(t.sidebar_icon))
                                            .child(div().truncate().child(*label))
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
                            .child(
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
                            ),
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
                        Some(select_trigger("set-provider", Some(provider_icon_for(&active, s)), label_of(&active), rems(12.), cx).into_any_element()),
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
                        Some(select_trigger("set-model", None, model_label, rems(12.), cx).into_any_element()),
                        &t,
                    ),
                    setting_row(
                        "Ausweichen auf",
                        Some(format!("Ist {} nicht erreichbar oder schlägt fehl, antwortet dieser Anbieter.", label_of(&active))),
                        None,
                        Some(
                            select_trigger(
                                "set-fallback",
                                fallback.as_deref().map(|f| provider_icon_for(f, s)),
                                fallback.as_deref().map(label_of).unwrap_or_else(|| "Nicht ausweichen".into()),
                                rems(12.),
                                cx,
                            )
                            .into_any_element(),
                        ),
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
                                Some(switch("md-mirror", mirror, cx).into_any_element()),
                                &t,
                            ),
                        ],
                        &t,
                    )
                    .into_any_element(),
                ]
            }
            SettingsTab::Appearance => self.appearance_page(cx),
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
                            Some(select_trigger("update-channel", None, if s.update_channel() == "beta" { "Beta".into() } else { "Stabil".into() }, rems(10.), cx).into_any_element()),
                            &t,
                        ),
                        setting_row("Automatisch prüfen", Some("Beim Start und alle 4 Stunden.".into()), None, Some(switch("auto-updates", s.auto_check_updates(), cx).into_any_element()), &t),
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
                                Some(switch("notif-enabled", s.notifications_enabled(), cx).into_any_element()),
                                &t,
                            ),
                            setting_row(
                                "Standard-Erinnerung",
                                Some("Neue Aufgaben mit Fälligkeitsdatum bekommen automatisch eine Erinnerung. Pro Eintrag änderbar.".into()),
                                None,
                                Some(select_trigger("default-reminder", None, time_label, rems(14.), cx).into_any_element()),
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
