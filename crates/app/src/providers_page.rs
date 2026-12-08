//! Settings › Provider (providers/ProvidersSettingsPage.tsx, ProviderInstanceCard.tsx, LocalProviderCard.tsx).

use crate::settings_view::{select_trigger, setting_row, switch};
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::provider_status::{AuthStatus, ProviderStatus};

/// providerStatus.ts getProviderSummary (+ LocalProviderCard's "Verbunden · N Modelle").
fn summary(p: Option<&ProviderStatus>, enabled: bool) -> (String, bool) {
    let Some(p) = p else { return ("Prüfe Provider-Status".into(), false) };
    if !enabled {
        return ("Deaktiviert".into(), false);
    }
    if p.id == "local" {
        return if p.installed {
            (p.version.as_deref().map(|v| format!("Verbunden · {v}")).unwrap_or_else(|| "Verbunden".into()), false)
        } else {
            (p.message.clone().unwrap_or_else(|| "Nicht erreichbar".into()), true)
        };
    }
    if !p.installed {
        return ("Nicht gefunden".into(), true);
    }
    let plan = p.auth.plan.as_deref().map(str::trim).filter(|s| !s.is_empty());
    match p.auth.status {
        AuthStatus::Unauthenticated => (plan.map(|l| format!("Nicht angemeldet · {l}")).unwrap_or_else(|| "Nicht angemeldet".into()), true),
        AuthStatus::Authenticated => (plan.map(|l| format!("Angemeldet · {l}")).unwrap_or_else(|| "Angemeldet".into()), false),
        _ if p.message.is_some() => ("Prüfung nötig".into(), false),
        _ => ("Verfügbar".into(), false),
    }
}

fn version_label(v: Option<&str>) -> Option<String> {
    v.map(|v| if v.starts_with(|c: char| c.is_ascii_digit()) { format!("v{v}") } else { v.to_string() })
}

/// db/input.tsx look for a text field (value or placeholder).
fn input_box(id: impl Into<ElementId>, value: &str, placeholder: &str, cx: &App) -> Stateful<Div> {
    let t = cx.tokens();
    div()
        .id(id)
        .flex()
        .h_8()
        .w(rems(14.))
        .items_center()
        .px(r(0.75) - px(1.))
        .rounded_lg()
        .border_1()
        .border_color(t.input)
        .bg(if t.dark { a(t.input, 0.32) } else { t.background })
        .shadow_xs5()
        .t_sm()
        .map(|d| if value.is_empty() { d.text_color(t.placeholder).child(placeholder.to_string()) } else { d.text_color(t.foreground).child(value.to_string()) })
}

impl Workspace {
    pub fn providers_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        let s = &self.settings;
        let selected = self.provider_selected.clone().unwrap_or_else(|| s.active_provider().to_string());
        let checked = if self.provider_checking || self.provider_status.is_empty() { "Prüfe …".to_string() } else { "Gerade geprüft".to_string() };
        let label_of = |id: &str| match id {
            "codex" => "Codex".to_string(),
            "local" => {
                let n = s.local_display_name();
                if n.is_empty() { "Lokales Modell".into() } else { n }
            }
            _ => "Claude Code".into(),
        };
        let selected_bg = over(a(t.foreground, if t.dark { 0.06 } else { 0.045 }), over(a(t.card, 0.4), t.background));
        let rows: Vec<AnyElement> = ["claude", "codex", "local"]
            .into_iter()
            .map(|id| {
                let st = self.provider_status.iter().find(|p| p.id == id);
                let enabled = s.provider(id).enabled;
                let (headline, bad) = summary(st, enabled);
                let is_sel = selected == id;
                let target = id.to_string();
                let hover = over(a(t.foreground, 0.025), over(a(t.card, 0.4), t.background));
                div()
                    .id(SharedString::from(format!("prov-{id}")))
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .cursor_pointer()
                    .map(|d| if is_sel { d.bg(selected_bg) } else { d.hover(move |s| s.bg(hover)) })
                    .child(div().flex().size_5().items_center().justify_center().child(provider_icon_for(id, s).size(px(18.))))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(div().t_sm().medium().child(label_of(id)))
                                    .when_some(version_label(st.and_then(|p| if id == "local" { None } else { p.version.as_deref() })), |d, v| {
                                        d.child(div().font_family("Cascadia Mono").t_xs().text_color(t.muted_foreground).child(v))
                                    })
                                    .when(st.is_some_and(|p| p.update_available), |d| d.child(lucide("circle-arrow-up").size_4().text_color(t.muted_foreground))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .t_xs()
                                    .text_color(t.muted_foreground)
                                    .when(bad, |d| d.child(div().size_1p5().rounded_full().bg(t.destructive)))
                                    .child(headline),
                            ),
                    )
                    .child(switch(SharedString::from(format!("prov-on-{id}")), enabled, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.provider_selected = Some(target.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        let mut card = div()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_xl()
            .border_1()
            .border_color(a(t.border, 0.6))
            .bg(over(a(t.card, 0.4), t.background))
            .shadow_xs5();
        for (i, r) in rows.into_iter().enumerate() {
            card = card.child(div().when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.5))).child(r));
        }
        card = card.child(div().border_t_1().border_color(a(t.border, 0.5)).child(self.provider_details(&selected, cx)));

        vec![
            div()
                .flex()
                .flex_col()
                .gap_2p5()
                .child(
                    div()
                        .flex()
                        .min_h_7()
                        .items_center()
                        .justify_between()
                        .px_4()
                        .child(div().t_base().semibold().child("Provider"))
                        .child(
                            button("prov-refresh", BtnVariant::GhostMuted, BtnSize::Xs, cx)
                                .child(lucide("refresh-cw").size_3p5())
                                .child(checked)
                                .on_click(cx.listener(|this, _, _, cx| this.refresh_provider_status(cx))),
                        ),
                )
                .child(card)
                .into_any_element(),
        ]
    }

    fn provider_details(&self, id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let s = &self.settings;
        let st = self.provider_status.iter().find(|p| p.id == id).cloned();
        let heading = |text: &str| div().px_4().pt_6().pb_1().t_lg().semibold().child(text.to_string());
        let label = if id == "local" {
            let n = s.local_display_name();
            if n.is_empty() { "Lokales Modell".to_string() } else { n }
        } else if id == "codex" {
            "Codex".into()
        } else {
            "Claude Code".into()
        };
        let mut col = div().flex().flex_col().pb_2().child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .pt_5()
                .pb_2()
                .child(provider_icon_for(id, s).size(px(20.)))
                .child(div().flex_1().t_lg().semibold().child(label.clone()))
                .children(self.cli_install_control(id, cx))
                .when_some(st.as_ref().and_then(|p| p.version.clone()), |d, v| d.child(div().font_family("Cascadia Mono").t_xs().text_color(t.muted_foreground).child(v))),
        );
        let (headline, _) = summary(st.as_ref(), s.provider(id).enabled);
        col = col.child(setting_row(
            "Status",
            Some(headline),
            None,
            Some(
                if id == "local" {
                    button("prov-test", BtnVariant::Outline, BtnSize::Default, cx).h_7().child(lucide("plug-zap").size_4()).child("Verbindung testen")
                } else {
                    button("prov-login", BtnVariant::Outline, BtnSize::Default, cx).h_7().child(lucide("log-in").size_4()).child("Anmelden")
                }
                .into_any_element(),
            ),
            &t,
        ));
        if id == "local" {
            let caps = self.local_caps.iter().find(|c| c.id == s.local_model()).or(self.local_caps.first());
            let effort = caps
                .map(|c| {
                    let d = c.effort_default.clone().unwrap_or_default();
                    let word = match d.as_str() {
                        "low" => "Niedrig",
                        "medium" => "Mittel",
                        "high" => "Hoch",
                        "xhigh" => "Sehr hoch",
                        "max" => "Max",
                        other => other,
                    };
                    if d.is_empty() { "Modell-Standard".to_string() } else { format!("Modell-Standard ({word})") }
                })
                .unwrap_or_else(|| "Modell-Standard".into());
            let icon_name = caps.and_then(|c| c.icon_key.clone()).map(|k| mindpalace_core::model_icons::icon_key_label(&k));
            let model = s.local_model().to_string();
            col = col
                .child(heading("Einrichtung"))
                .child(setting_row(
                    "Server-URL",
                    Some("Adresse des OpenAI-kompatiblen Servers (vLLM, Ollama, LM Studio …). Ohne Pfad wird /v1 ergänzt.".into()),
                    None,
                    Some(input_box("local-url", s.local_base_url(), "http://…:8000/v1", cx).into_any_element()),
                    &t,
                ))
                .child(setting_row(
                    "Anzeigename",
                    Some("So heißt das Modell in Mindpalace, z. B. in der Anbieterauswahl.".into()),
                    None,
                    Some(input_box("local-name", &s.local_display_name(), "Talos", cx).into_any_element()),
                    &t,
                ))
                .child(setting_row(
                    "Modell",
                    Some("Vom Server gemeldete Modelle. „Automatisch“ nimmt das erste.".into()),
                    None,
                    Some(select_trigger("local-model", None, if model.is_empty() { "Automatisch".into() } else { model.clone() }, rems(14.), cx).into_any_element()),
                    &t,
                ))
                .child(setting_row(
                    "Denkaufwand",
                    Some(format!("Vom Server gemessene Stufen für {}, als reasoning_effort übergeben. Mehr Aufwand dauert länger.", if model.is_empty() { "das Modell" } else { &model })),
                    None,
                    Some(select_trigger("local-effort", None, effort, rems(14.), cx).into_any_element()),
                    &t,
                ))
                .child(setting_row(
                    "API-Schlüssel",
                    Some("Optional. Wird als Bearer-Token mitgeschickt.".into()),
                    None,
                    Some(input_box("local-key", if s.local_api_key().is_empty() { "" } else { "••••••••" }, "Nicht nötig", cx).into_any_element()),
                    &t,
                ))
                .child(setting_row(
                    "Icon",
                    Some("Wird am Modellnamen erkannt (wie in Talos). Eigenes Icon optional: PNG, SVG, JPG oder WebP bis 256 KB.".into()),
                    icon_name.map(|n| {
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .pt_1()
                            .child(provider_icon_for("local", s).size(px(18.)).text_color(t.foreground))
                            .child(format!("Automatisch erkannt: {n}"))
                            .into_any_element()
                    }),
                    Some(button("local-icon", BtnVariant::Outline, BtnSize::Default, cx).h_7().child(lucide("image").size_4()).child("Icon wählen …").into_any_element()),
                    &t,
                ))
                .child(heading("Modelle"))
                .child(
                    div()
                        .px_4()
                        .pt_3()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .t_xs()
                                .text_color(t.muted_foreground)
                                .child("Ausgeblendete Modelle erscheinen nicht in der Modellauswahl. Welches Modell verwendet wird, legst du oben oder unter Allgemein fest."),
                        )
                        .child(div().t_xs().text_color(t.muted_foreground).child(format!(
                            "{} · 1 verwendet",
                            if self.local_caps.len() == 1 { "1 Modell".to_string() } else { format!("{} Modelle", self.local_caps.len()) }
                        )))
                        .child(div().t_xs().medium().text_color(t.muted_foreground).child("Verwendet"))
                        .children(self.local_caps.iter().map(|c| {
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .px_1()
                                .pb_2()
                                .child(lucide("check").size_4().text_color(t.primary))
                                .child(div().flex_1().t_sm().child(c.id.clone()))
                                .child(div().t_xs().text_color(t.muted_foreground).child("Schnell · Standard"))
                                .child(div().opacity(0.64).child(switch(SharedString::from(format!("m-{}", c.id)), true, cx)))
                        })),
                );
        } else if let Some(p) = st {
            col = col.child(setting_row(
                "Programm",
                Some(p.binary_path.clone().unwrap_or_else(|| p.message.clone().unwrap_or_default())),
                None,
                None,
                &t,
            ));
            if let Some(acc) = p.auth.account.clone() {
                col = col.child(setting_row("Konto", Some(acc), None, None, &t));
            }
        }
        col
    }
}
