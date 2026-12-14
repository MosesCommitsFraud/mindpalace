//! Settings › Nutzung: header (usage/UsagePage.tsx) and the "Limits" view (UsageLimits.tsx pooled cards).
//! The cost/token history lives in usage_history_view.rs.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::usage_limits::{self as ul, LimitPace, ProviderUsage, UsageWindow};

/// Period choices (UsagePage WINDOW_OPTIONS) and metrics (METRIC_OPTIONS): value, label.
fn periods() -> [(&'static str, &'static str); 4] {
    [("1", tr!("24 Std.", "24 h")), ("7", tr!("7 Tage", "7 days")), ("30", tr!("30 Tage", "30 days")), ("90", tr!("90 Tage", "90 days"))]
}

fn metrics() -> [(&'static str, &'static str); 3] {
    [("cost", tr!("Kosten", "Cost")), ("tokens", "Tokens"), ("limits", "Limits")]
}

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

    /// The whole page body: its own header row (provider filter, period, metric, refresh) and a wide
    /// page container with the limits or the token/cost history.
    pub fn usage_page(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let metric = self.ui.usage_metric.clone();
        let limits = metric != "cost" && metric != "tokens";
        if !limits && self.usage_history.report.is_none() && !self.usage_history.loading {
            let ws = cx.entity();
            cx.defer(move |cx| ws.update(cx, |ws, cx| ws.refresh_usage_history(cx)));
        }
        let hidden: Vec<&str> = self.ui.usage_hidden.iter().map(String::as_str).collect();
        let shown: Vec<&str> = ul::PROVIDER_ORDER.iter().copied().filter(|p| !hidden.contains(p)).collect();
        let filter_label = match shown.as_slice() {
            s if s.len() == ul::PROVIDER_ORDER.len() => tr!("Alle Anbieter", "All providers").to_string(),
            [] => tr!("Keine Anbieter", "No providers").to_string(),
            [one] => if *one == "claude" { "Claude Code".to_string() } else { "Codex".to_string() },
            s => trf!("{} Anbieter", "{} providers", s.len()),
        };
        let mut filter = vec![crate::select::MenuEntry::item("layers", tr!("Alle Anbieter", "All providers"), |ws, cx| {
            let all = ws.ui.usage_hidden.is_empty();
            ws.update_ui(|u| u.usage_hidden = if all { ul::PROVIDER_ORDER.iter().map(|s| s.to_string()).collect() } else { vec![] }, cx);
            ws.refresh_usage_history(cx);
        })
        .no_icon()
        .checked(hidden.is_empty()), crate::select::MenuEntry::Separator];
        for p in ul::PROVIDER_ORDER {
            let on = !hidden.contains(&p);
            filter.push(
                crate::select::MenuEntry::item("layers", if p == "claude" { "Claude Code" } else { "Codex" }, move |ws, cx| {
                    ws.update_ui(|u| if on { u.usage_hidden.push(p.to_string()) } else { u.usage_hidden.retain(|x| x != p) }, cx);
                    ws.refresh_usage_history(cx);
                })
                .no_icon()
                .checked(on),
            );
        }
        let hover = t.accent;
        let busy = if limits { self.usage_loading } else { self.usage_history.loading };
        let days = self.ui.usage_days.to_string();
        let window_label = (!limits).then(|| self.usage_history.report.as_ref().map(|r| r.window.label())).flatten();
        let body = if limits { self.usage_limits_body(cx).into_any_element() } else { self.usage_history_body(cx).into_any_element() };
        // the header spans the settings page next to the navigation (@container/usage-header)
        let f = self.settings_frame();
        let header_w = f.modal_w - f.nav_w;
        let rem = self.rem_px;
        let compact = header_w < 56. * rem;
        let wide = header_w >= 60. * rem;
        let refresh = |cx: &mut Context<Self>| {
            button("usage-refresh", BtnVariant::GhostMuted, BtnSize::IconSm, cx)
                .child(if busy { dot_loader("usage-busy", 3., &t).into_any_element() } else { lucide("refresh-cw").size_4().into_any_element() })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if limits {
                        this.refresh_usage(cx)
                    } else {
                        this.refresh_usage_history(cx)
                    }
                }))
        };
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
                    .gap_3()
                    .pl_5()
                    .pr(px(96.))
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_2p5()
                            .t_sm()
                            // WorkspaceBreadcrumb: "Nutzung / <filter>"
                            // the page's title line, with the provider filter beside it
                            .child(div().t_lg().semibold().text_color(t.foreground).child(tracked(tr!("Nutzung", "Usage"), px(-0.3))))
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
                    // the period only where it fits whole (Electron: @7xl), never cut to "2. D…"
                    .when_some(window_label.filter(|_| wide), |d, l| d.child(div().flex_shrink_0().whitespace_nowrap().mono().t_px(12., 16.).text_color(t.faint).child(l)))
                    .when(compact, |d| {
                        // below 56rem (Electron @4xl/usage-header) period and metric become compact ghost selects
                        let ghost = |id: &'static str, label: &str| {
                            div()
                                .id(id)
                                .flex()
                                .h_7()
                                .items_center()
                                .gap_1()
                                .px(r(0.5) - px(1.))
                                .rounded_md()
                                .cursor_pointer()
                                .t_sm()
                                .medium()
                                .text_color(t.muted_foreground)
                                .hover(move |s| s.bg(hover).text_color(t.foreground))
                                .child(label.to_string())
                                .child(lucide("chevron-down").size_3p5().flex_shrink_0())
                        };
                        let opts = |list: &[(&str, &str)]| list.iter().map(|(v, l)| crate::select::SelectOption::new(*v, *l)).collect::<Vec<_>>();
                        let metric_key = if limits { "limits" } else { metric.as_str() };
                        let metric_label = metrics().iter().find(|m| m.0 == metric_key).map_or("Limits", |m| m.1);
                        let days_label = periods().iter().find(|p| p.0 == days).map_or(tr!("30 Tage", "30 days"), |p| p.1);
                        d.child(
                            div()
                                .ml_auto()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .when(!limits, |d| {
                                    d.child(crate::select::select("usage-days-c", ghost("usage-days-ct", days_label), rems(8.), opts(&periods()), &days, |ws, v, cx| {
                                        let n: u32 = v.parse().unwrap_or(30);
                                        if n != ws.ui.usage_days {
                                            ws.update_ui(|u| u.usage_days = n, cx);
                                            ws.refresh_usage_history(cx);
                                        }
                                    }, cx))
                                })
                                .child(crate::select::select("usage-metric-c", ghost("usage-metric-ct", metric_label), rems(8.), opts(&metrics()), metric_key, |ws, v, cx| {
                                    ws.update_ui(|u| u.usage_metric = v.to_string(), cx);
                                    if v == "limits" {
                                        ws.refresh_usage(cx);
                                    }
                                }, cx))
                                .child(refresh(cx)),
                        )
                    })
                    .when(!compact, |d| d.child(
                        div()
                            .ml_auto()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_2()
                            .when(!limits, |d| {
                                d.child(crate::select::segmented(
                                    "usage-days",
                                    &periods(),
                                    &days,
                                    |ws, v, _, cx| {
                                        let n: u32 = v.parse().unwrap_or(30);
                                        if n != ws.ui.usage_days {
                                            ws.update_ui(|u| u.usage_days = n, cx);
                                            ws.refresh_usage_history(cx);
                                        }
                                    },
                                    cx,
                                ))
                            })
                            .child(crate::select::segmented(
                                "usage-metric",
                                &metrics(),
                                if limits { "limits" } else { metric.as_str() },
                                |ws, v, _, cx| {
                                    ws.update_ui(|u| u.usage_metric = v.to_string(), cx);
                                    if v == "limits" {
                                        ws.refresh_usage(cx);
                                    }
                                },
                                cx,
                            ))
                            .child(refresh(cx)),
                    )),
            )
            .child(div().id("usage-scroll").flex_1().min_h_0().overflow_y_scroll().child(body))
    }

    /// The Limits view: one pooled card per provider and the notices below.
    fn usage_limits_body(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let now = mindpalace_core::time::now_ms();
        let hidden: Vec<&str> = self.ui.usage_hidden.iter().map(String::as_str).collect();
        let visible = ul::visible_usage(&self.usage, &hidden);
        let pools: Vec<&ProviderUsage> = ul::pools(&visible).into_iter().map(|i| visible[i]).collect();
        let notices = ul::limit_notices(&visible);
        let mut content = div().mx_auto().flex().flex_col().w_full().max_w(rems(64.)).gap_8().px_6().pt_6().pb_12();
        if self.usage.is_empty() {
            content = content.child(div().t_sm().text_color(t.muted_foreground).child(if self.usage_loading { tr!("Lade Limits …", "Loading limits …") } else { ul::empty_text() }));
        }
        for u in pools {
            content = content.child(self.usage_pool(u, now, cx));
        }
        if !notices.is_empty() {
            // a quiet plate: only the mark carries the warning colour
            content = content.child(
                plate(&t)
                    .flex()
                    .items_start()
                    .gap_2p5()
                    .px(r(1.))
                    .py_3()
                    .child(lucide("triangle-alert").size_4().mt_0p5().flex_shrink_0().text_color(t.warning_foreground))
                    .child(div().flex().flex_col().gap_1().t_sm().text_color(t.foreground).children(notices)),
            );
        }
        content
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
                .child(caps(&w.label, t))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_2()
                        .child(div().mono().text_size(px(28.)).line_height(px(34.)).child(ul::remaining_figure(w)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .pb_1()
                                .t_sm()
                                .text_color(t.muted_foreground)
                                .child(tr!("übrig", "left"))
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
