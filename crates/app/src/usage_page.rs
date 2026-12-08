//! Settings › Nutzung, "Limits" view (usage/UsagePage.tsx header + UsageLimits.tsx pooled cards).

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::usage_limits::{self as ul, LimitPace, ProviderUsage, UsageWindow};

impl Workspace {
    /// Loads the subscription limits of Claude Code and Codex in the background.
    pub fn refresh_usage(&mut self, cx: &mut Context<Self>) {
        if self.usage_loading {
            return;
        }
        self.usage_loading = true;
        let settings = self.settings.clone();
        cx.spawn(async move |this, cx| {
            let usage = cx.background_spawn(async move { ul::all_usage(&settings) }).await;
            this.update(cx, |this, cx| {
                this.usage = usage;
                this.usage_loading = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The whole page body: its own header row and a wide page container.
    pub fn usage_page(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let now = mindpalace_core::time::now_ms();
        let hidden: Vec<&str> = self.ui.usage_hidden.iter().map(String::as_str).collect();
        let visible = ul::visible_usage(&self.usage, &hidden);
        let shown: Vec<&str> = ul::PROVIDER_ORDER.iter().copied().filter(|p| !hidden.contains(p)).collect();
        let filter_label = match shown.as_slice() {
            s if s.len() == ul::PROVIDER_ORDER.len() => "Alle Anbieter".to_string(),
            [] => "Keine Anbieter".to_string(),
            [one] => if *one == "claude" { "Claude Code".to_string() } else { "Codex".to_string() },
            s => format!("{} Anbieter", s.len()),
        };
        let mut filter = vec![crate::select::MenuEntry::item("layers", "Alle Anbieter", |ws, cx| {
            let all = ws.ui.usage_hidden.is_empty();
            ws.update_ui(|u| u.usage_hidden = if all { ul::PROVIDER_ORDER.iter().map(|s| s.to_string()).collect() } else { vec![] }, cx);
        })
        .no_icon()
        .checked(hidden.is_empty()), crate::select::MenuEntry::Separator];
        for p in ul::PROVIDER_ORDER {
            let on = !hidden.contains(&p);
            filter.push(
                crate::select::MenuEntry::item("layers", if p == "claude" { "Claude Code" } else { "Codex" }, move |ws, cx| {
                    ws.update_ui(|u| if on { u.usage_hidden.push(p.to_string()) } else { u.usage_hidden.retain(|x| x != p) }, cx);
                })
                .no_icon()
                .checked(on),
            );
        }
        let pools: Vec<&ProviderUsage> = ul::pools(&visible).into_iter().map(|i| visible[i]).collect();
        let notices = ul::limit_notices(&visible);
        let hover = t.accent;
        let mut content = div().mx_auto().flex().flex_col().w_full().max_w(rems(64.)).gap_8().px_6().pt_6().pb_12();
        if self.usage.is_empty() {
            content = content.child(div().t_sm().text_color(t.muted_foreground).child(if self.usage_loading { "Lade Limits …" } else { ul::EMPTY_TEXT }));
        }
        for u in pools {
            content = content.child(self.usage_pool(u, now, cx));
        }
        if !notices.is_empty() {
            let warn_bg = over(a(t.warning, if t.dark { 0.12 } else { 0.08 }), t.background);
            content = content.child(
                div()
                    .flex()
                    .items_start()
                    .gap_2p5()
                    .rounded_xl()
                    .border_1()
                    .border_color(a(t.warning, 0.32))
                    .bg(warn_bg)
                    .px(r(1.))
                    .py_3()
                    .text_color(t.warning_foreground)
                    .child(lucide("triangle-alert").size_4().mt_0p5().flex_shrink_0())
                    .child(div().flex().flex_col().gap_1().t_sm().medium().children(notices)),
            );
        }
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .flex()
                    .min_h_12()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1()
                    .border_b_1()
                    .border_color(t.border)
                    .pl_5()
                    .pr_2()
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .items_center()
                            .gap_2p5()
                            .t_sm()
                            .child(crate::select::menu(
                                "usage-filter",
                                div()
                                    .id("usage-filter-t")
                                    .flex()
                                    .h_7()
                                    .items_center()
                                    .gap_1()
                                    .px_1p5()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .medium()
                                    .hover(move |s| s.bg(hover))
                                    .child(filter_label)
                                    .child(lucide("chevron-down").size_3p5().text_color(t.muted_foreground)),
                                filter,
                                rems(12.),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .ml_auto()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(div().px_2().t_sm().text_color(t.muted_foreground).child("Limits"))
                            .child(
                                button("usage-refresh", BtnVariant::GhostMuted, BtnSize::IconSm, cx)
                                    .child(lucide("refresh-cw").size_4())
                                    .on_click(cx.listener(|this, _, _, cx| this.refresh_usage(cx))),
                            ),
                    ),
            )
            .child(div().id("usage-scroll").flex_1().min_h_0().overflow_y_scroll().child(content))
    }

    fn usage_pool(&self, u: &ProviderUsage, now: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let id = if u.id == "claude" { "claude" } else { "codex" };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .t_sm()
                    .medium()
                    .text_color(t.muted_foreground)
                    .child(div().flex().size_5().items_center().justify_center().child(provider_icon_for(id, &self.settings).size_4()))
                    .child(ul::usage_provider_label(id)),
            )
            .children(u.windows.iter().map(|w| window_card(w, id, now, &t)))
    }
}

/// PoolWindowCard: label, big remaining figure with "übrig" and the pace icon, a bar with the pace tick.
fn window_card(w: &UsageWindow, key: &str, now: i64, t: &crate::theme::Tokens) -> impl IntoElement {
    let remaining = ul::remaining_percent(w) as f32;
    let pace = ul::pace_remaining_percent(w, now);
    let pace_icon = ul::pace_of(w, now).map(|p| match p {
        LimitPace::Ahead => "trending-up",
        LimitPace::On => "gauge",
        LimitPace::Under => "trending-down",
    });
    surface_card(t)
        .flex_row()
        .items_center()
        .gap_x_6()
        .px_5()
        .py_4()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .w(rems(11.))
                .flex_shrink_0()
                .child(div().t_sm().medium().text_color(t.muted_foreground).child(w.label.clone()))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2()
                        .child(div().text_size(rems(1.875)).line_height(rems(2.25)).semibold().child(ul::remaining_figure(w)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .pb_1()
                                .t_sm()
                                .text_color(t.muted_foreground)
                                .child("übrig")
                                .when_some(pace_icon, |d, i| d.child(lucide(i).size_3p5())),
                        ),
                ),
        )
        // what is left as a static dot meter; the pace mark is a fully lit column
        .child(div().flex_1().min_w_0().child(crate::dotscope::meter(
            format!("usage-{key}-{}", w.label),
            remaining / 100.,
            pace.map(|p| p as f32 / 100.),
            t,
        )))
}
