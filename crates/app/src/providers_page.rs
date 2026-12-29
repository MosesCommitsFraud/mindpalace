//! Settings › Provider (providers/ProvidersSettingsPage.tsx, ProviderInstanceCard.tsx, LocalProviderCard.tsx).

use crate::select::{SelectOption, select};
use crate::settings_view::{select_trigger, setting_row, switch};
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::provider_status::{AuthStatus, ProviderStatus};

/// providerStatus.ts getProviderSummary (+ LocalProviderCard's "Verbunden · N Modelle").
fn summary(p: Option<&ProviderStatus>, enabled: bool) -> (String, bool) {
    let Some(p) = p else { return (tr!("Prüfe Provider-Status", "Checking provider status").into(), false) };
    if !enabled {
        return (tr!("Deaktiviert", "Turned off").into(), false);
    }
    if p.id == "local" {
        return if p.installed {
            (p.version.as_deref().map(|v| trf!("Verbunden · {v}", "Connected · {v}")).unwrap_or_else(|| tr!("Verbunden", "Connected").into()), false)
        } else {
            (p.message.clone().unwrap_or_else(|| tr!("Nicht erreichbar", "Not reachable").into()), true)
        };
    }
    if !p.installed {
        return (tr!("Nicht gefunden", "Not found").into(), true);
    }
    let plan = p.auth.plan.as_deref().map(str::trim).filter(|s| !s.is_empty());
    match p.auth.status {
        AuthStatus::Unauthenticated => (plan.map(|l| trf!("Nicht angemeldet · {l}", "Not signed in · {l}")).unwrap_or_else(|| tr!("Nicht angemeldet", "Not signed in").into()), true),
        AuthStatus::Authenticated => (plan.map(|l| trf!("Angemeldet · {l}", "Signed in · {l}")).unwrap_or_else(|| tr!("Angemeldet", "Signed in").into()), false),
        _ if p.message.is_some() => (tr!("Prüfung nötig", "Needs attention").into(), false),
        _ => (tr!("Verfügbar", "Available").into(), false),
    }
}

fn version_label(v: Option<&str>) -> Option<String> {
    v.map(|v| if v.starts_with(|c: char| c.is_ascii_digit()) { format!("v{v}") } else { v.to_string() })
}

/// Effort levels per provider (ProviderInstanceCard.tsx effortOptions).
fn effort_options(id: &str) -> Vec<(&'static str, &'static str)> {
    let mut v = vec![("", tr!("CLI-Standard", "CLI default")), ("low", tr!("Niedrig", "Low")), ("medium", tr!("Mittel", "Medium")), ("high", tr!("Hoch", "High")), ("xhigh", tr!("Sehr hoch", "Very high"))];
    if id == "claude" {
        v.push(("max", tr!("Maximal", "Maximum")));
    }
    v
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

/// The editable text fields of the provider page (DraftInput: saved on Enter or when the field loses focus).
pub struct ProviderFields {
    pub claude_bin: Entity<InputState>,
    pub codex_bin: Entity<InputState>,
    pub codex_home: Entity<InputState>,
    pub local_url: Entity<InputState>,
    pub local_name: Entity<InputState>,
    pub local_key: Entity<InputState>,
    _subs: Vec<Subscription>,
}

fn key_placeholder() -> &'static str {
    tr!("Nicht nötig", "Not required")
}

impl ProviderFields {
    /// After a language change.
    pub fn retranslate(&self, window: &mut Window, cx: &mut App) {
        self.local_key.update(cx, |s, cx| s.set_placeholder(key_placeholder(), window, cx));
    }

    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let s = mindpalace_core::settings::Settings::load();
        // (setting, placeholder, masked)
        let specs: [(&'static str, &'static str, bool); 6] = [
            ("/providers/claude/binaryPath", "claude", false),
            ("/providers/codex/binaryPath", "codex", false),
            ("/providers/codex/homePath", "~/.codex", false),
            ("/providers/local/baseUrl", "http://…:8000/v1", false),
            ("/providers/local/displayName", tr!("Lokales Modell", "Local model"), false),
            ("/providers/local/apiKey", key_placeholder(), true),
        ];
        let mut subs = vec![];
        let mut fields = vec![];
        for (ptr, placeholder, masked) in specs {
            let value = s.str_value(ptr).to_string();
            let e = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).masked(masked));
            e.update(cx, |st, cx| st.set_value(value, window, cx));
            subs.push(cx.subscribe_in(&e, window, move |ws, input, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    let v = input.read(cx).value().trim().to_string();
                    if ws.settings.str_value(ptr) != v {
                        ws.set_setting(ptr, serde_json::json!(v), cx);
                        // a new path or server is checked right away
                        if ptr != "/providers/local/displayName" {
                            ws.refresh_provider_status(cx);
                        }
                    }
                }
            }));
            fields.push(e);
        }
        let mut it = fields.into_iter();
        let mut next = || it.next().expect("field");
        Self { claude_bin: next(), codex_bin: next(), codex_home: next(), local_url: next(), local_name: next(), local_key: next(), _subs: subs }
    }

    fn bin(&self, id: &str) -> &Entity<InputState> {
        if id == "codex" { &self.codex_bin } else { &self.claude_bin }
    }
}

/// A text field (DraftInput): compact, hairline, Linear-style.
pub fn text_field(input: &Entity<InputState>, t: &crate::theme::Tokens) -> AnyElement {
    div()
        .w(rems(16.))
        .h(px(30.))
        .flex()
        .items_center()
        .rounded_control()
        .border_1()
        .border_color(t.border)
        .bg(if t.dark { a(t.foreground, 0.035) } else { t.card })
        .px(px(10.))
        .child(Input::new(input).appearance(false).px_0().t_sm())
        .into_any_element()
}

/// A read-only field (the path Mindpalace picked for its own Codex).
fn readonly_field(value: &str, placeholder: &str, t: &crate::theme::Tokens) -> AnyElement {
    div()
        .w(rems(16.))
        .h(px(30.))
        .flex()
        .items_center()
        .rounded_control()
        .border_1()
        .border_color(a(t.border, 0.7))
        .px(px(10.))
        .t_sm()
        .text_color(t.muted_foreground)
        .child(div().min_w_0().truncate().child(if value.is_empty() { placeholder.to_string() } else { value.to_string() }))
        .into_any_element()
}

/// modelPreferences.ts PROVIDER_MODELS: (slug, name, value written to modelQuick / modelDefault).
fn provider_models(id: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    match id {
        "claude" => vec![("haiku", "Claude Haiku", "haiku"), ("sonnet", "Claude Sonnet", "sonnet"), ("opus", "Claude Opus", "opus")],
        "codex" => vec![("default", tr!("CLI-Standard", "CLI default"), ""), ("gpt-5.5", "GPT-5.5", "gpt-5.5"), ("gpt-5.4-mini", "GPT-5.4 mini", "gpt-5.4-mini")],
        _ => vec![],
    }
}

impl Workspace {
    pub fn providers_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        let s = &self.settings;
        let selected = self.provider_selected.clone().unwrap_or_else(|| s.active_provider().to_string());
        // the team's AI is set up under Geräte
        let selected = if selected == "gateway" { "claude".to_string() } else { selected };
        let checked = if self.provider_checking || self.provider_status.is_empty() { tr!("Prüfe …", "Checking …").to_string() } else { tr!("Gerade geprüft", "Just checked").to_string() };
        let label_of = |id: &str| match id {
            "codex" => "Codex".to_string(),
            "local" => {
                let n = s.local_display_name();
                if n.is_empty() { tr!("Lokales Modell", "Local model").into() } else { n }
            }
            _ => "Claude Code".into(),
        };
        let selected_bg = over(a(t.foreground, if t.dark { 0.05 } else { 0.035 }), t.card);
        // @min-[48rem]/providers: list and details side by side in one card of fixed height
        let f = self.settings_frame();
        let rem = self.rem_px;
        let two_col = f.content_w >= 48. * rem;
        // the details sit next to the 17rem list in two columns
        crate::settings_view::set_row_width(if two_col { f.content_w - 17. * rem - 1. } else { f.content_w }, rem);
        let ids = ["claude", "codex", "local"];
        let last = ids.len() - 1;
        let rows: Vec<AnyElement> = ids
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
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
                    // GPUI clips children to the card's rectangle, not its rounded corners: the outer rows carry the
                    // card's inner radius themselves so the selection fill and hover keep the rounded corners
                    .when(i == 0, |d| if two_col { d.rounded_tl(px(9.)) } else { d.rounded_t(px(9.)) })
                    .when(i == last && !two_col, |d| d.rounded_b(px(9.)))
                    .map(|d| if is_sel { d.bg(selected_bg) } else { d.hover(move |s| s.bg(hover)) })
                    // the chosen row: a lit Hex dot in the gutter and a lit top edge, instead of a side bar
                    .when(is_sel, |d| {
                        let edge = t.plate_edge;
                        d.shadow(vec![BoxShadow { color: edge, offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true }])

                    })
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
                                        d.child(div().mono().t_xs().text_color(t.muted_foreground).child(v))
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
                                    .map(|d| if bad { d.child(lucide("circle-alert").size_3p5().flex_shrink_0().text_color(t.destructive_foreground)) } else { d.child(div().flex().flex_shrink_0().size_3p5().items_center().justify_center().child(lit_dot(enabled, 5., &t))) })
                                    .child(div().min_w_0().truncate().child(headline)),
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

        let fade = |el: Div| {
            el.with_animation(
                SharedString::from(format!("prov-fade-{selected}")),
                Animation::new(crate::ui::anim_ms(160)).with_easing(ease_out_quint()),
                |el, d| el.opacity(d),
            )
        };
        let mut list = div().flex().flex_col();
        for (i, r) in rows.into_iter().enumerate() {
            list = list.child(div().when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.8))).child(r));
        }
        let body: AnyElement = if two_col {
            // h-[min(44rem,100dvh-11rem)] min-h-[32rem], grid-cols-[17rem_1fr]
            let h = (44. * rem).min(self.viewport.1 - 11. * rem).max(32. * rem);
            surface_card(&t)
                .flex_row()
                .h(px(h))
                .child(
                    div()
                        .id("prov-list")
                        .w(rems(17.))
                        .h_full()
                        .flex_shrink_0()
                        .overflow_y_scroll()
                        .border_r_1()
                        .border_color(a(t.border, 0.8))
                        .rounded_l(px(9.))
                        .bg(a(t.muted, 0.1))
                        .child(list),
                )
                .child(div().id("prov-detail").flex_1().min_w_0().h_full().overflow_y_scroll().child(fade(div().child(self.provider_details(&selected, cx)))))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .child(surface_card(&t).child(list))
                .child(div().h_4())
                .child(fade(surface_card(&t).child(self.provider_details(&selected, cx))))
                .into_any_element()
        };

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
                        .child(div().flex().flex_1().items_center().gap_2().mr_4().child(caps(tr!("Anbieter", "Providers"), &t)).child(div().flex_1().h_px().bg(a(t.border, 0.8))))
                        .child(
                            button("prov-refresh", BtnVariant::GhostMuted, BtnSize::Xs, cx)
                                .map(|b| if self.provider_checking { b.child(crate::dotscope::working("prov-check", &t)) } else { b.child(lucide("refresh-cw").size_3p5()) })
                                .child(checked)
                                .on_click(cx.listener(|this, _, _, cx| this.refresh_provider_status(cx))),
                        ),
                )
                .child(body)
                .into_any_element(),
        ]
    }

    fn provider_details(&self, id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let s = &self.settings;
        let st = self.provider_status.iter().find(|p| p.id == id).cloned();
        let heading = |text: &str| div().mx_4().mt_4().pt_4().pb_1().border_t_1().border_color(a(t.border, 0.8)).child(caps(text, &t));
        let label = if id == "local" {
            let n = s.local_display_name();
            if n.is_empty() { tr!("Lokales Modell", "Local model").to_string() } else { n }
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
                .when_some(st.as_ref().and_then(|p| p.version.clone()), |d, v| d.child(div().mono().t_xs().text_color(t.muted_foreground).child(v))),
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
                    .child(tr!("Verbindung testen", "Test connection"))
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_provider_status(cx)))
                    .into_any_element()
            }),
            &t,
        ));
        if id == "local" {
            let caps = self.local_caps.iter().find(|c| c.id == s.local_model()).or(self.local_caps.first()).cloned();
            let icon_name = caps.as_ref().and_then(|c| c.icon_key.clone()).map(|k| mindpalace_core::model_icons::icon_key_label(&k));
            let model = s.local_model().to_string();
            let f = &self.provider_fields;
            let mut model_opts = vec![SelectOption::new("", tr!("Automatisch (erstes Modell)", "Automatic (first model)"))];
            if !model.is_empty() && !self.local_caps.iter().any(|c| c.id == model) {
                model_opts.push(SelectOption::new(model.clone(), model.clone()));
            }
            model_opts.extend(self.local_caps.iter().map(|c| SelectOption::new(c.id.clone(), c.id.clone())));
            col = col
                .child(heading(tr!("Einrichtung", "Setup")))
                .child(setting_row(
                    tr!("Server-URL", "Server URL"),
                    None,
                    None,
                    Some(text_field(&f.local_url, &t)),
                    &t,
                ))
                .child(setting_row(
                    tr!("Anzeigename", "Display name"),
                    Some(tr!("So heißt das Modell in Mindpalace. Leer: „Lokales Modell“.", "The model's name in Mindpalace. Empty: “Local model”.").into()),
                    None,
                    Some(text_field(&f.local_name, &t)),
                    &t,
                ))
                .child(setting_row(
                    tr!("Modell", "Model"),
                    None,
                    None,
                    Some(
                        select(
                            "local-model",
                            select_trigger("local-model-t", None, if model.is_empty() { tr!("Automatisch", "Automatic").into() } else { model.clone() }, rems(16.), cx),
                            rems(16.),
                            model_opts,
                            &model,
                            |ws, v, cx| ws.set_setting("/providers/local/model", serde_json::json!(v), cx),
                            cx,
                        )
                        .into_any_element(),
                    ),
                    &t,
                ));
            // LocalEffortRow: only when the server measurably offers levels
            if let Some(c) = caps.as_ref().filter(|c| !c.efforts.is_empty()) {
                let label = |l: &str| mindpalace_core::model_catalog::effort_label(l).to_string();
                let server = c.effort_default.as_deref().map(|d| trf!("Modell-Standard ({})", "Model default ({})", label(d))).unwrap_or_else(|| tr!("Modell-Standard", "Model default").into());
                let current = s.provider("local").effort_default;
                let current = if c.efforts.contains(&current) { current } else { String::new() };
                let shown = if current.is_empty() { server.clone() } else { label(&current) };
                let opts = std::iter::once(SelectOption::new("", server)).chain(c.efforts.iter().map(|e| SelectOption::new(e.clone(), label(e)))).collect();
                let (efforts, cap) = (c.efforts.clone(), c.effort_default.clone());
                col = col.child(setting_row(
                    tr!("Denkaufwand", "Reasoning effort"),
                    Some(trf!("Vom Server gemessene Stufen für {}, als reasoning_effort übergeben. Mehr Aufwand dauert länger.", "Levels measured on the server for {}, passed as reasoning_effort. More effort takes longer.", c.id)),
                    None,
                    Some(
                        select("local-effort", select_trigger("local-effort-t", Some(lucide("brain")), shown, rems(16.), cx), rems(16.), opts, &current, move |ws, v, cx| {
                            // short tasks stay at most at the model's own level
                            let capi = cap.as_ref().and_then(|d| efforts.iter().position(|e| e == d));
                            let i = efforts.iter().position(|e| e == v);
                            let quick = match (capi, i) {
                                (Some(ci), Some(i)) if i > ci => efforts[ci].clone(),
                                _ => v.to_string(),
                            };
                            ws.set_setting("/providers/local/effortDefault", serde_json::json!(v), cx);
                            ws.set_setting("/providers/local/effortQuick", serde_json::json!(quick), cx);
                        }, cx)
                        .into_any_element(),
                    ),
                    &t,
                ));
            }
            col = col
                .child(setting_row(tr!("API-Schlüssel", "API key"), None, None, Some(text_field(&f.local_key, &t)), &t))
                .child(setting_row(
                    "Icon",
                    None,
                    icon_name.map(|n| {
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .pt_1()
                            .child(provider_icon_for("local", s).size(px(18.)))
                            .child(trf!("Automatisch erkannt: {n}", "Detected automatically: {n}"))
                            .into_any_element()
                    }),
                    Some(button("local-icon", BtnVariant::Outline, BtnSize::Default, cx).h_7().child(lucide("image").size_4()).child(tr!("Icon wählen …", "Choose icon …")).into_any_element()),
                    &t,
                ))
                .child(heading(tr!("Modelle", "Models")))
                .child(self.models_section(id, tr!("Ausgeblendete Modelle erscheinen nicht in der Modellauswahl. Welches Modell verwendet wird, legst du oben oder unter Allgemein fest.", "Hidden models do not appear in the model picker. You choose which model is used above or under General."), cx));
        } else {
            let ps = s.provider(id);
            let source = st.as_ref().and_then(|p| p.source.as_ref()).map(|src| format!("{src:?}"));
            if let Some(p) = st.as_ref() {
                if p.update_available {
                    col = col.child(setting_row(
                        "Update",
                        Some(trf!("Version {} ist verfügbar (installiert: {}).", "Version {} is available (installed: {}).",
                            p.latest_version.clone().unwrap_or_default(),
                            p.version.clone().unwrap_or_else(|| "?".into())
                        )),
                        None,
                        Some(button("prov-update", BtnVariant::Outline, BtnSize::Sm, cx).child(lucide("circle-arrow-up").size_4()).child(tr!("Aktualisieren", "Update")).into_any_element()),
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
                        .child(tr!("Angemeldet", "Signed in"))
                        .when_some(account, |d, acc| d.child(tr!("als", "as")).child(redacted(id, &acc, &t)))
                        .when_some(p.auth.plan.clone(), |d, plan| d.child(div().text_color(t.muted_foreground).child(format!("· {plan}"))))
                        .into_any_element()
                } else if !p.installed {
                    div().child(trf!("Installiere {label}, um dich anzumelden.", "Install {label} to sign in.")).into_any_element()
                } else {
                    div().child(tr!("Melde dich auf diesem Rechner an.", "Sign in on this computer.")).into_any_element()
                };
                col = col.child(
                    div()
                        .min_h_12()
                        .px_4()
                        .py_2p5()
                        .flex()
                        .items_center()
                        .gap_6()
                        .child(div().flex_1().min_w_0().flex().flex_col().gap_0p5().child(div().t_sm().medium().child(tr!("Konto", "Account"))).child(div().t_xs().text_color(t.muted_foreground).child(desc)))
                        .child(button("prov-acc", BtnVariant::Outline, BtnSize::Sm, cx).child(if signed_in { tr!("Konto wechseln", "Switch account") } else { tr!("Anmelden", "Sign in") })),
                );
                col = col.child(setting_row(
                    tr!("Programm", "Program"),
                    Some(p.binary_path.as_deref().map(break_anywhere).unwrap_or_else(|| p.message.clone().unwrap_or_else(|| tr!("Nicht installiert", "Not installed").into()))),
                    source.map(|src| div().child(trf!("Quelle: {src}", "Source: {src}")).into_any_element()),
                    None,
                    &t,
                ));
            }
            // DevBench's managed Codex: Mindpalace picked the program, the path is shown read-only
            let managed = id == "codex" && st.as_ref().is_some_and(|p| matches!(p.source, Some(mindpalace_core::provider_status::BinarySource::Managed)));
            let f = &self.provider_fields;
            col = col.child(heading(tr!("Laufzeit", "Runtime"))).child(if managed {
                setting_row(
                    tr!("Programmpfad", "Program path"),
                    Some(tr!("Von Mindpalace gewählt.", "Chosen by Mindpalace.").into()),
                    None,
                    Some(readonly_field(st.as_ref().and_then(|p| p.binary_path.as_deref()).unwrap_or(""), tr!("Nicht installiert", "Not installed"), &t)),
                    &t,
                )
            } else {
                setting_row(
                    tr!("Programmpfad", "Program path"),
                    Some(trf!("Pfad zur {}-Programmdatei. Leer lassen für automatische Erkennung.", "Path to the {} executable. Leave empty to detect it automatically.", if id == "codex" { "Codex" } else { "Claude" })),
                    None,
                    Some(text_field(f.bin(id), &t)),
                    &t,
                )
            });
            if id == "codex" {
                col = col.child(setting_row(
                    tr!("CODEX_HOME-Pfad", "CODEX_HOME path"),
                    Some(if managed { tr!("Gemeinsame Codex-Konfiguration, Sitzungen und Zustand.", "Shared Codex configuration, sessions and state.") } else { tr!("Eigenes Codex-Verzeichnis für Konfiguration und Anmeldung.", "Your own Codex directory for configuration and sign-in.") }.into()),
                    None,
                    Some(text_field(&f.codex_home, &t)),
                    &t,
                ));
            }
            let efforts = effort_options(id);
            let effort_label = efforts.iter().find(|(v, _)| *v == ps.effort_default).map(|(_, l)| l.to_string()).unwrap_or_else(|| ps.effort_default.clone());
            let pid = id.to_string();
            col = col.child(setting_row(
                tr!("Denkaufwand", "Reasoning effort"),
                Some(trf!("{} Mehr Aufwand dauert länger und verbraucht mehr Kontingent.", "{} More effort takes longer and uses more of your allowance.",
                    if id == "claude" { tr!("Wird als --effort übergeben.", "Passed as --effort.") } else { tr!("Wird als model_reasoning_effort übergeben.", "Passed as model_reasoning_effort.") }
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
            col = col.child(heading(tr!("Modelle", "Models"))).child(self.models_section(
                id,
                tr!("Ausgeblendete Modelle erscheinen nicht in der Modellauswahl. Welches Modell verwendet wird, legst du unter Allgemein fest.", "Hidden models do not appear in the model picker. You choose which model is used under General."),
                cx,
            ));
        }
        col
    }

    /// ProviderModelsSection: the provider's models, the ones in use first (with their slot), then the ones shown in
    /// the chat's model picker, then the hidden ones. A switch hides a model from the picker.
    fn models_section(&self, id: &str, note: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let s = &self.settings;
        // (slug, name, roles)
        let models: Vec<(String, String, Vec<&'static str>)> = if id == "local" {
            let configured = s.local_model().to_string();
            let mut ids: Vec<String> = self.local_caps.iter().map(|c| c.id.clone()).collect();
            if !configured.is_empty() && !ids.contains(&configured) {
                ids.insert(0, configured.clone());
            }
            let used = if configured.is_empty() { ids.first().cloned().unwrap_or_default() } else { configured };
            ids.into_iter().map(|m| { let roles = if m == used { vec![tr!("Schnell", "Fast"), tr!("Standard", "Default")] } else { vec![] }; (m.clone(), m, roles) }).collect()
        } else {
            let ps = s.provider(id);
            provider_models(id)
                .into_iter()
                .map(|(slug, name, value)| {
                    let mut roles = vec![];
                    if ps.model_quick == value {
                        roles.push(tr!("Schnell", "Fast"));
                    }
                    if ps.model_default == value {
                        roles.push(tr!("Standard", "Default"));
                    }
                    (slug.to_string(), name.to_string(), roles)
                })
                .collect()
        };
        let hidden = self.ui.hidden_models.get(id).cloned().unwrap_or_default();
        let is_hidden = |slug: &str, roles: &[&str]| roles.is_empty() && hidden.iter().any(|h| h == slug);
        let mut ordered: Vec<&(String, String, Vec<&'static str>)> = models.iter().filter(|m| !m.2.is_empty()).collect();
        ordered.extend(models.iter().filter(|m| m.2.is_empty() && !is_hidden(&m.0, &m.2)));
        ordered.extend(models.iter().filter(|m| is_hidden(&m.0, &m.2)));
        let used_n = models.iter().filter(|m| !m.2.is_empty()).count();
        let hidden_n = models.iter().filter(|m| is_hidden(&m.0, &m.2)).count();
        let togglable: Vec<String> = models.iter().filter(|m| m.2.is_empty()).map(|m| m.0.clone()).collect();
        let all_hidden = !togglable.is_empty() && togglable.iter().all(|s| hidden.contains(s));
        let mut counts = if models.len() == 1 { tr!("1 Modell", "1 model").to_string() } else { trf!("{} Modelle", "{} models", models.len()) };
        if used_n > 0 {
            counts.push_str(&trf!(" · {used_n} verwendet", " · {used_n} in use"));
        }
        if hidden_n > 0 {
            counts.push_str(&trf!(" · {hidden_n} ausgeblendet", " · {hidden_n} hidden"));
        }
        let pid = id.to_string();
        let mut list = div().flex().flex_col().mt_2().mx(px(-8.));
        let mut last_group = "";
        for (i, (slug, name, roles)) in ordered.into_iter().enumerate() {
            let hid = is_hidden(slug, roles);
            let group = if !roles.is_empty() { "used" } else if hid { "hidden" } else { "visible" };
            if group != last_group {
                let label = match group {
                    "used" => Some(tr!("Verwendet", "In use")),
                    "visible" if used_n > 0 => Some(tr!("Alle", "All")),
                    "hidden" => Some(tr!("In der Auswahl ausgeblendet", "Hidden in the picker")),
                    _ => None,
                };
                if let Some(l) = label {
                    list = list.child(div().px_2().pb_1p5().when(i == 0, |d| d.pt_1()).when(i > 0, |d| d.pt_4()).text_size(rems(0.6875)).text_color(t.muted_foreground).child(l));
                }
                last_group = group;
            }
            let used = !roles.is_empty();
            let (pid, sl) = (pid.clone(), slug.clone());
            let hover = a(t.muted, 0.3);
            list = list.child(
                div()
                    .flex()
                    .h_7()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .rounded_md()
                    .hover(move |s| s.bg(hover))
                    .when(hid, |d| d.opacity(0.5))
                    .child(div().flex().size_6().flex_shrink_0().items_center().justify_center().when(used, |d| d.child(lucide("check").size_3().text_color(t.foreground))))
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .flex_1()
                            .items_center()
                            .gap_2()
                            .child(div().flex_shrink_0().t_xs().text_color(if hid { t.muted_foreground } else { a(t.foreground, 0.9) }).child(name.clone()))
                            .when(name != slug, |d| d.child(div().min_w_0().truncate().mono().text_size(rems(0.6875)).text_color(a(t.muted_foreground, 0.7)).child(slug.clone()))),
                    )
                    .child(div().flex_shrink_0().text_size(rems(0.6875)).text_color(a(t.muted_foreground, 0.7)).child(roles.join(" · ")))
                    .child(
                        div().when(used, |d| d.opacity(0.5)).child(
                            switch(SharedString::from(format!("show-{id}-{slug}")), !hid, cx).when(!used, |sw| {
                                sw.on_click(cx.listener(move |ws, _, _, cx| {
                                    let (pid, sl) = (pid.clone(), sl.clone());
                                    ws.update_ui(
                                        move |u| {
                                            let h = u.hidden_models.entry(pid).or_default();
                                            if let Some(i) = h.iter().position(|x| *x == sl) {
                                                h.remove(i);
                                            } else {
                                                h.push(sl);
                                            }
                                        },
                                        cx,
                                    );
                                }))
                            }),
                        ),
                    ),
            );
        }
        if models.is_empty() {
            list = list.child(div().px_2().py_2().t_xs().text_color(t.muted_foreground).child(tr!("Für diesen Provider sind keine Modelle bekannt.", "No models are known for this provider.")));
        }
        let pid = id.to_string();
        div()
            .px_4()
            .pt_3()
            .pb_2()
            .flex()
            .flex_col()
            .child(div().mb_3().t_xs().text_color(t.muted_foreground).child(note.to_string()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(!togglable.is_empty(), |d| {
                        d.child(button(SharedString::from(format!("bulk-{id}")), BtnVariant::GhostMuted, BtnSize::Xs, cx).child(if all_hidden { tr!("Alle einblenden", "Show all") } else { tr!("Alle ausblenden", "Hide all") }).on_click(cx.listener(
                            move |ws, _, _, cx| {
                                let (pid, togglable) = (pid.clone(), togglable.clone());
                                ws.update_ui(
                                    move |u| {
                                        let h = u.hidden_models.entry(pid).or_default();
                                        if all_hidden {
                                            h.retain(|x| !togglable.contains(x));
                                        } else {
                                            for s in togglable {
                                                if !h.contains(&s) {
                                                    h.push(s);
                                                }
                                            }
                                        }
                                    },
                                    cx,
                                );
                            },
                        )))
                    })
                    .child(div().t_xs().text_color(t.muted_foreground).child(counts)),
            )
            .child(list)
            .into_any_element()
    }
}
