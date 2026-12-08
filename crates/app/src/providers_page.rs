//! Settings › Provider (providers/ProvidersSettingsPage.tsx, ProviderInstanceCard.tsx, LocalProviderCard.tsx).

use crate::select::{SelectOption, select};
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

/// Effort levels per provider (ProviderInstanceCard.tsx effortOptions).
fn effort_options(id: &str) -> Vec<(&'static str, &'static str)> {
    let mut v = vec![("", "CLI-Standard"), ("low", "Niedrig"), ("medium", "Mittel"), ("high", "Hoch"), ("xhigh", "Sehr hoch")];
    if id == "claude" {
        v.push(("max", "Maximal"));
    }
    v
}

/// Models per provider (modelPreferences.ts PROVIDER_MODELS).
fn model_options(id: &str) -> Vec<(&'static str, &'static str)> {
    match id {
        "claude" => vec![("", "CLI-Standard"), ("haiku", "Claude Haiku"), ("sonnet", "Claude Sonnet"), ("opus", "Claude Opus")],
        _ => vec![("", "CLI-Standard"), ("gpt-5.5", "GPT-5.5"), ("gpt-5.4-mini", "GPT-5.4 mini")],
    }
}

/// An e-mail shown masked (RedactedSensitiveText.tsx): a row of dim Hex-style dots over the hidden text; hovering
/// the chip reveals it.
fn redacted(id: &str, value: &str, t: &crate::theme::Tokens) -> Stateful<Div> {
    let group = SharedString::from(format!("redact-{id}"));
    let n = value.chars().count().clamp(6, 28);
    let fg = t.foreground;
    div()
        .id(SharedString::from(format!("redact-{id}")))
        .group(group.clone())
        .relative()
        .flex()
        .items_center()
        .px_1p5()
        .rounded(px(4.))
        .bg(a(t.foreground, if t.dark { 0.06 } else { 0.05 }))
        .cursor_pointer()
        .child(div().truncate().text_color(transparent_black()).group_hover(group.clone(), move |s| s.text_color(fg)).child(value.to_string()))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .gap(px(3.))
                .px_2()
                .group_hover(group, |s| s.opacity(0.))
                .children((0..n).map(|i| div().size(px(3.)).rounded_full().bg(a(t.foreground, if i % 4 == 0 { 0.35 } else { 0.2 })))),
        )
}

/// A text field look (value or placeholder): compact, hairline, Linear-style.
fn input_box(id: impl Into<ElementId>, value: &str, placeholder: &str, cx: &App) -> Stateful<Div> {
    let t = cx.tokens();
    div()
        .id(id)
        .flex()
        .h(px(30.))
        .w(rems(14.))
        .items_center()
        .px(px(10.))
        .rounded_control()
        .border_1()
        .border_color(t.border)
        .bg(if t.dark { a(t.foreground, 0.035) } else { t.card })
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
        let selected_bg = over(a(t.foreground, if t.dark { 0.05 } else { 0.035 }), t.card);
        let rows: Vec<AnyElement> = ["claude", "codex", "local"]
            .into_iter()
            .map(|id| {
                let st = self.provider_status.iter().find(|p| p.id == id);
                let enabled = s.provider(id).enabled;
                let (headline, bad) = summary(st, enabled);
                let is_sel = selected == id;
                let target = id.to_string();
                let hover = over(a(t.foreground, 0.025), t.card);
                div()
                    .id(SharedString::from(format!("prov-{id}")))
                    .relative()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .cursor_pointer()
                    .map(|d| if is_sel { d.bg(selected_bg) } else { d.hover(move |s| s.bg(hover)) })
                    // Linear: the chosen row gets a thin bar at its leading edge
                    .when(is_sel, |d| d.child(div().absolute().left_0().top_2().bottom_2().w(px(2.)).rounded_r(px(2.)).bg(t.foreground)))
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
                                    .child(lucide(if bad { "circle-alert" } else { "circle-check" }).size_3p5().text_color(if bad { t.destructive_foreground } else { a(t.muted_foreground, 0.8) }))
                                    .child(headline),
                            ),
                    )
                    .child({
                        let key = format!("/providers/{id}/enabled");
                        switch(SharedString::from(format!("prov-on-{id}")), enabled, cx).on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.set_setting(&key, serde_json::json!(!enabled), cx);
                            this.refresh_provider_status(cx);
                        }))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.provider_selected = Some(target.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        let mut card = surface_card(&t);
        for (i, r) in rows.into_iter().enumerate() {
            card = card.child(div().when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.8))).child(r));
        }
        let details = surface_card(&t).child(self.provider_details(&selected, cx)).with_animation(
            SharedString::from(format!("prov-fade-{selected}")),
            Animation::new(std::time::Duration::from_millis(160)).with_easing(ease_out_quint()),
            |el, d| el.opacity(d),
        );

        vec![
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .min_h_6()
                        .items_end()
                        .justify_between()
                        .px_1()
                        .child(div().t_sm().medium().text_color(t.muted_foreground).child("Anbieter"))
                        .child(
                            button("prov-refresh", BtnVariant::GhostMuted, BtnSize::Xs, cx)
                                .map(|b| if self.provider_checking { b.child(crate::dotscope::working("prov-check", &t)) } else { b.child(lucide("refresh-cw").size_3p5()) })
                                .child(checked)
                                .on_click(cx.listener(|this, _, _, cx| this.refresh_provider_status(cx))),
                        ),
                )
                .child(card)
                .child(div().h_4())
                .child(details)
                .into_any_element(),
        ]
    }

    fn provider_details(&self, id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let s = &self.settings;
        let st = self.provider_status.iter().find(|p| p.id == id).cloned();
        let heading = |text: &str| div().mx_4().mt_4().pt_4().pb_1().border_t_1().border_color(a(t.border, 0.8)).t_xs().medium().text_color(t.muted_foreground).child(text.to_string());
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
                .pt_4()
                .pb_1()
                .child(provider_icon_for(id, s).size(px(18.)))
                .child(div().flex_1().t_base().semibold().child(label.clone()))
                .children(self.cli_install_control(id, cx))
                .when_some(st.as_ref().and_then(|p| p.version.clone()), |d, v| d.child(div().font_family("Cascadia Mono").t_xs().text_color(t.muted_foreground).child(v))),
        );
        let (headline, _) = summary(st.as_ref(), s.provider(id).enabled);
        col = col.child(setting_row(
            "Status",
            Some(headline),
            None,
            // Claude / Codex sign in from the "Konto" row below
            (id == "local").then(|| {
                button("prov-test", BtnVariant::Outline, BtnSize::Sm, cx)
                    .child(lucide("plug-zap").size_4())
                    .child("Verbindung testen")
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_provider_status(cx)))
                    .into_any_element()
            }),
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
                                .child(lucide("check").size_4().text_color(t.foreground))
                                .child(div().flex_1().t_sm().child(c.id.clone()))
                                .child(div().t_xs().text_color(t.muted_foreground).child("Schnell · Standard"))
                                .child(div().opacity(0.64).child(switch(SharedString::from(format!("m-{}", c.id)), true, cx)))
                        })),
                );
        } else {
            let ps = s.provider(id);
            let source = st.as_ref().and_then(|p| p.source.as_ref()).map(|src| format!("{src:?}"));
            if let Some(p) = st.as_ref() {
                if p.update_available {
                    col = col.child(setting_row(
                        "Update",
                        Some(format!(
                            "Version {} ist verfügbar (installiert: {}).",
                            p.latest_version.clone().unwrap_or_default(),
                            p.version.clone().unwrap_or_else(|| "?".into())
                        )),
                        None,
                        Some(button("prov-update", BtnVariant::Outline, BtnSize::Sm, cx).child(lucide("circle-arrow-up").size_4()).child("Aktualisieren").into_any_element()),
                        &t,
                    ));
                }
                let signed_in = matches!(p.auth.status, mindpalace_core::provider_status::AuthStatus::Authenticated);
                let account = p.auth.account.clone().filter(|a| !a.trim().is_empty());
                let desc: AnyElement = if signed_in {
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child("Angemeldet")
                        .when_some(account, |d, acc| d.child("als").child(redacted(id, &acc, &t)))
                        .when_some(p.auth.plan.clone(), |d, plan| d.child(div().text_color(t.muted_foreground).child(format!("· {plan}"))))
                        .into_any_element()
                } else if !p.installed {
                    div().child(format!("Installiere {label}, um dich anzumelden.")).into_any_element()
                } else {
                    div().child("Melde dich auf diesem Rechner an.").into_any_element()
                };
                col = col.child(
                    div()
                        .min_h_12()
                        .px_4()
                        .py_2p5()
                        .flex()
                        .items_center()
                        .gap_6()
                        .child(div().flex_1().min_w_0().flex().flex_col().gap_0p5().child(div().t_sm().medium().child("Konto")).child(div().t_xs().text_color(t.muted_foreground).child(desc)))
                        .child(button("prov-acc", BtnVariant::Outline, BtnSize::Sm, cx).child(if signed_in { "Konto wechseln" } else { "Anmelden" })),
                );
                col = col.child(setting_row(
                    "Programm",
                    Some(p.binary_path.clone().unwrap_or_else(|| p.message.clone().unwrap_or_else(|| "Nicht installiert".into()))),
                    source.map(|src| div().child(format!("Quelle: {src}")).into_any_element()),
                    None,
                    &t,
                ));
            }
            col = col
                .child(heading("Laufzeit"))
                .child(setting_row(
                    "Programmpfad",
                    Some(format!("Pfad zur {label}-Programmdatei. Leer lassen für automatische Erkennung.")),
                    None,
                    Some(input_box("prov-bin", &ps.binary_path, id, cx).into_any_element()),
                    &t,
                ));
            if id == "codex" {
                col = col.child(setting_row(
                    "CODEX_HOME-Pfad",
                    Some("Eigenes Codex-Verzeichnis für Konfiguration und Anmeldung.".into()),
                    None,
                    Some(input_box("prov-home", s.codex_home(), "~/.codex", cx).into_any_element()),
                    &t,
                ));
            }
            let models = model_options(id);
            let model_label = models.iter().find(|(v, _)| *v == ps.model_default).map(|(_, l)| l.to_string()).unwrap_or_else(|| ps.model_default.clone());
            let pid = id.to_string();
            col = col.child(setting_row(
                "Modell",
                Some("Für Ausformulieren, Fragen und Zusammenfassen.".into()),
                None,
                Some(
                    select(
                        "prov-model",
                        select_trigger("prov-model-t", None, model_label, rems(14.), cx),
                        rems(14.),
                        models.into_iter().map(|(v, l)| SelectOption::new(v, l)).collect(),
                        &ps.model_default,
                        move |ws, v, cx| ws.set_setting(&format!("/providers/{pid}/modelDefault"), serde_json::json!(v), cx),
                        cx,
                    )
                    .into_any_element(),
                ),
                &t,
            ));
            let efforts = effort_options(id);
            let effort_label = efforts.iter().find(|(v, _)| *v == ps.effort_default).map(|(_, l)| l.to_string()).unwrap_or_else(|| ps.effort_default.clone());
            let pid = id.to_string();
            col = col.child(setting_row(
                "Denkaufwand",
                Some(format!(
                    "{} Mehr Aufwand dauert länger und verbraucht mehr Kontingent.",
                    if id == "claude" { "Wird als --effort übergeben." } else { "Wird als model_reasoning_effort übergeben." }
                )),
                None,
                Some(
                    select(
                        "prov-effort",
                        select_trigger("prov-effort-t", Some(lucide("brain")), effort_label, rems(14.), cx),
                        rems(14.),
                        efforts.into_iter().map(|(v, l)| SelectOption::new(v, l)).collect(),
                        &ps.effort_default,
                        move |ws, v, cx| {
                            // short tasks stay a step lighter than the default effort (Electron)
                            let quick = if matches!(v, "high" | "xhigh" | "max") { "medium" } else { v };
                            ws.set_setting(&format!("/providers/{pid}/effortDefault"), serde_json::json!(v), cx);
                            ws.set_setting(&format!("/providers/{pid}/effortQuick"), serde_json::json!(quick), cx);
                        },
                        cx,
                    )
                    .into_any_element(),
                ),
                &t,
            ));
        }
        col
    }
}
