//! Settings › Nutzung, "Kosten" and "Tokens" views (usage/UsagePage.tsx UsageOverview,
//! UsageProviderChart.tsx, UsageShareBar.tsx). Reading and adding up the transcripts is
//! mindpalace_core::usage_history; this draws the figures in the Hex look: mono numbers, ink levels
//! instead of colours, a column chart of hairlines.

use crate::theme::{ActiveTokens as _, Tokens};
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::usage_history::{self as uh, Provider, UsageReport};
use std::sync::{Arc, Mutex};

/// State of the history views.
#[derive(Default)]
pub struct UsageHistory {
    /// The last answered window; kept on screen (dimmed) while a new one loads.
    pub report: Option<UsageReport>,
    pub loading: bool,
    /// A scan was asked for while one ran; it reruns with the newest settings.
    pub again: bool,
    /// Parsed transcripts survive between scans.
    pub scanner: Arc<Mutex<uh::Scanner>>,
    /// Aufschlüsselung by period instead of by model.
    pub by_time: bool,
    /// Chart column under the pointer.
    pub hover: Option<usize>,
}

/// Ink level of a provider in the chart and the legend (monochrome: Codex full, Claude lighter).
fn ink(p: Provider, t: &Tokens) -> Hsla {
    match p {
        Provider::Codex => t.foreground,
        Provider::Claude => a(t.foreground, if t.dark { 0.5 } else { 0.42 }),
    }
}

impl Workspace {
    /// Scans the transcripts of the enabled, shown providers for the chosen period in the background.
    pub fn refresh_usage_history(&mut self, cx: &mut Context<Self>) {
        if self.usage_history.loading {
            self.usage_history.again = true;
            return;
        }
        self.usage_history.loading = true;
        self.usage_history.again = false;
        cx.notify();
        let hidden = self.ui.usage_hidden.clone();
        let on = |id: &str| self.settings.provider(id).enabled && !hidden.iter().any(|h| h == id);
        let sources = uh::default_sources(on("claude"), on("codex"), self.settings.codex_home());
        let window = uh::make_window(self.ui.usage_days, mindpalace_core::time::now_ms());
        let scanner = self.usage_history.scanner.clone();
        cx.spawn(async move |this, cx| {
            let report = cx
                .background_spawn(async move {
                    let mut sc = scanner.lock().unwrap_or_else(|e| e.into_inner());
                    sc.scan(&sources, &window, uh::snapshot_rates())
                })
                .await;
            this.update(cx, |this, cx| {
                let h = &mut this.usage_history;
                h.report = Some(report);
                h.loading = false;
                h.hover = None;
                if h.again {
                    this.refresh_usage_history(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn usage_history_body(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let page = div().mx_auto().flex().flex_col().w_full().max_w(rems(64.)).gap_8().px_6().pt_6().pb_12();
        let Some(r) = self.usage_history.report.as_ref() else {
            return page.child(div().flex().items_center().gap_3().py_12().justify_center().t_sm().text_color(t.muted_foreground).child(dot_loader("usage-first", 4., &t)).child(tr!("Lese die Verläufe von Claude Code und Codex …", "Reading the histories of Claude Code and Codex …")));
        };
        let by_cost = self.ui.usage_metric != "tokens";
        let dim = self.usage_history.loading;
        let fig = |v: f64, tok: u64| if by_cost { uh::format_eur(v) } else { uh::format_tokens(tok) };
        let hourly = r.window.hourly.is_some();
        let providers = r.active_providers(by_cost);
        // Electron: figures and chart side by side from lg (a 1024px window), stacked below
        let stacked = self.viewport.0 < 1024.;
        let rem = self.rem_px;
        let f = self.settings_frame();
        let page_w = (f.modal_w - f.nav_w).min(64. * rem) - 3. * rem;
        let chart_w = page_w - if stacked { 0. } else { 20. * rem } - 3.75 * rem;

        // left column: the big figure and one block per provider
        let mut left = div().flex().flex_col().gap_5().map(|d| if stacked { d.w_full() } else { d.w(rems(18.)) }).flex_shrink_0().child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().mono().text_size(px(34.)).line_height(px(40.)).text_color(t.foreground).when(dim, |d| d.opacity(0.4)).child(fig(r.cost_usd, r.total_tokens())))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .t_xs()
                        .text_color(t.muted_foreground)
                        .child(uh::sessions_label(r.sessions))
                        .when(by_cost, |d| d.child(tr!("· API-Schätzung", "· API estimate")))
                        .when(by_cost && r.unpriced_share() > 0., |d| {
                            d.child(div().text_color(t.faint).child(trf!("· {} ohne Preis", "· {} unpriced", uh::format_percent(r.unpriced_share()))))
                        }),
                ),
        );
        for p in &providers {
            let share = if by_cost { p.cost_share } else { p.token_share };
            let sub = if by_cost {
                trf!("{} · {} der Kosten · {} Tokens", "{} · {} of the cost · {} tokens", uh::sessions_label(p.sessions), uh::format_percent(share), uh::format_tokens(p.tokens))
            } else {
                trf!("{} · {} der Tokens · {}", "{} · {} of the tokens · {}", uh::sessions_label(p.sessions), uh::format_percent(share), uh::format_eur(p.cost_usd))
            };
            left = left.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .t_sm()
                            .child(div().size(px(7.)).flex_shrink_0().rounded_full().bg(ink(p.provider, &t)))
                            .child(provider_icon_for(p.provider.id(), &self.settings).size_4().flex_shrink_0())
                            .child(div().min_w_0().truncate().child(p.provider.label()))
                            .child(div().ml_auto().flex_shrink_0().mono().medium().when(dim, |d| d.opacity(0.4)).child(fig(p.cost_usd, p.tokens))),
                    )
                    .child(div().pl(px(15.)).t_xs().text_color(t.muted_foreground).when(dim, |d| d.opacity(0.4)).child(sub)),
            );
        }
        if providers.is_empty() {
            left = left.child(div().t_sm().text_color(t.muted_foreground).child(tr!("Keine Aktivität in diesem Zeitraum.", "No activity in this period.")));
        }

        let chart_title = match (hourly, by_cost) {
            (true, true) => tr!("Kosten pro Stunde", "Cost per hour"),
            (true, false) => tr!("Verarbeitete Tokens pro Stunde", "Tokens processed per hour"),
            (false, true) => tr!("Kosten pro Tag", "Cost per day"),
            (false, false) => tr!("Verarbeitete Tokens pro Tag", "Tokens processed per day"),
        };
        let top = div()
            .flex()
            .when(stacked, |d| d.flex_col())
            .gap_8()
            .child(left)
            .child(div().flex().flex_col().gap_3().flex_1().min_w_0().child(caps(chart_title, &t)).child(self.usage_chart(r, by_cost, chart_w, cx)));

        // Summen
        let metric = |label: &str, value: String| {
            div().flex().flex_col().gap_1().min_w(rems(5.5)).flex_1().child(caps(label, &t)).child(div().mono().t_base().text_color(t.foreground).when(dim, |d| d.opacity(0.4)).child(value))
        };
        let sums = div().flex().flex_col().gap_3().child(caps(tr!("Summen", "Totals"), &t)).child(
            plate(&t)
                .flex()
                .flex_wrap()
                .gap_x_4()
                .gap_y_4()
                .px_5()
                .py_4()
                .child(metric(tr!("Verarbeitet", "Processed"), uh::format_tokens(r.total_tokens())))
                .child(metric(tr!("Aus Cache", "From cache"), uh::format_tokens(r.totals.cached_input)))
                .child(metric(tr!("Ohne Cache", "Uncached"), uh::format_tokens(r.totals.uncached_input)))
                .child(metric(tr!("Ausgabe", "Output"), uh::format_tokens(r.totals.output)))
                .child(metric(tr!("Cache-Ersparnis", "Cache savings"), uh::format_eur(r.cache_savings_usd))),
        )
        .child(div().mono().t_px(12., 16.).text_color(t.faint).child(trf!("Kosten in Euro, umgerechnet aus US-Dollar (1 $ = {} €, gerundet)", "Cost in euros, converted from US dollars ($1 = €{}, rounded)", format!("{:.2}", uh::USD_EUR).replace('.', ","))));

        // share bars
        let shares = (r.total_tokens() > 0).then(|| {
            let fg = t.foreground;
            let lv = |p: f32| a(fg, p);
            let (label, segs, money): (&str, Vec<(&str, f64, Hsla)>, bool) = if by_cost {
                let c = &r.category;
                (
                    tr!("Kosten nach Art", "Cost by type"),
                    vec![
                        (tr!("Eingabe", "Input"), c.input, lv(0.6)),
                        (tr!("Cache-Lesen", "Cache read"), c.cache_read, lv(0.28)),
                        (tr!("Cache-Schreiben", "Cache write"), c.cache_write, lv(0.78)),
                        (tr!("Ausgabe", "Output"), c.output, lv(1.)),
                        (tr!("Sonstiges", "Other"), if r.unsplit_cost_usd >= 0.005 { r.unsplit_cost_usd } else { 0. }, lv(0.44)),
                    ],
                    true,
                )
            } else {
                let x = &r.totals;
                (
                    tr!("Tokens nach Art", "Tokens by type"),
                    vec![
                        (tr!("Eingabe", "Input"), x.uncached_input as f64, lv(0.6)),
                        (tr!("Cache-Lesen", "Cache read"), x.cached_input as f64, lv(0.28)),
                        (tr!("Cache-Schreiben", "Cache write"), x.cache_creation as f64, lv(0.78)),
                        (tr!("Ausgabe", "Output"), x.output as f64, lv(1.)),
                    ],
                    false,
                )
            };
            let mut out = div().flex().when(stacked, |d| d.flex_col()).gap_x_12().gap_y_8().child(share_bar(label, &segs, money, dim, &t));
            if by_cost && r.fast_cost_usd + r.ultrafast_cost_usd > 0. {
                let standard = (r.cost_usd - r.fast_cost_usd - r.ultrafast_cost_usd).max(0.);
                out = out.child(share_bar(
                    tr!("Kosten nach Tempo", "Cost by speed"),
                    &[("Standard", standard, lv(0.34)), (tr!("Schnell", "Fast"), r.fast_cost_usd, lv(0.66)), (tr!("Ultraschnell", "Ultrafast"), r.ultrafast_cost_usd, lv(1.))],
                    true,
                    dim,
                    &t,
                ));
            }
            out
        });

        let by_time = self.usage_history.by_time;
        let breakdown = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div().flex().items_center().justify_between().gap_3().child(caps(tr!("Aufschlüsselung", "Breakdown"), &t)).child(crate::select::segmented(
                    "usage-breakdown",
                    &[("model", tr!("Modell", "Model")), ("time", if hourly { tr!("Stunde", "Hour") } else { tr!("Tag", "Day") })],
                    if by_time { "time" } else { "model" },
                    |ws, v, _, cx| {
                        ws.usage_history.by_time = v == "time";
                        cx.notify();
                    },
                    cx,
                )),
            )
            .child(if by_time { self.breakdown_by_time(r, dim, cx).into_any_element() } else { self.breakdown_by_model(r, by_cost, dim, cx).into_any_element() });

        page.when(r.malformed > 0, |d| {
            d.child(div().t_sm().text_color(t.muted_foreground).child(if r.malformed == 1 {
                tr!("1 fehlerhafter oder widersprüchlicher Nutzungseintrag wurde übersprungen; die Nutzung ist eventuell unvollständig.", "1 invalid or conflicting usage record was skipped, so totals may be incomplete.").to_string()
            } else {
                trf!("{} fehlerhafte oder widersprüchliche Nutzungseinträge wurden übersprungen; die Nutzung ist eventuell unvollständig.", "{} invalid or conflicting usage records were skipped, so totals may be incomplete.", r.malformed)
            }))
        })
        .child(top)
        .child(sums)
        .children(shares)
        .child(breakdown)
    }

    /// Stacked columns per day or hour, one ink level per provider; hovering a column names its figures.
    fn usage_chart(&self, r: &UsageReport, by_cost: bool, width: f32, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let value = |f: &uh::Figure| if by_cost { f.cost_usd } else { f.tokens as f64 };
        let peak = r.periods.iter().map(|p| if by_cost { p.cost_usd } else { p.tokens as f64 }).fold(0., f64::max);
        let (max, ticks) = uh::nice_scale(peak, 4);
        let fmt_tick = |v: f64| {
            if v == 0. {
                "0".to_string()
            } else if by_cost {
                if max >= 10. { format!("{} €", uh::format_count((v * uh::USD_EUR).round() as u64)) } else { uh::format_eur(v) }
            } else {
                uh::format_tokens(v as u64)
            }
        };
        let height = rems(13.);
        let n = r.periods.len().max(1);
        let label_every = match n {
            0..=8 => 1,
            9..=24 => if n <= 12 { 2 } else { 4 },
            25..=31 => 5,
            _ => 15,
        };
        // never closer than a label is wide ("12. Dez." in 10px mono, ~4rem), so narrow charts don't overprint
        let room = (width / n as f32).max(1.);
        let label_every = label_every.max((4. * self.rem_px / room).ceil() as usize);
        let hover = self.usage_history.hover;
        let grid = a(t.foreground, if t.dark { 0.07 } else { 0.08 });
        let empty_col = a(t.foreground, if t.dark { 0.06 } else { 0.07 });
        let gap = if n > 60 { px(1.) } else if n > 20 { px(2.) } else { px(4.) };

        // the line above the chart: legend, or the figures of the hovered column
        let info = match hover.and_then(|i| r.periods.get(i).map(|p| (i, p))) {
            Some((i, p)) => div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x_4()
                .gap_y_1()
                .t_xs()
                .child(div().mono().text_color(t.foreground).child(r.window.period_label(i)))
                .children(Provider::ALL.iter().filter(|pv| p.by_provider[pv.index()].tokens > 0 || p.by_provider[pv.index()].cost_usd > 0.).map(|pv| {
                    let f = p.by_provider[pv.index()];
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .text_color(t.muted_foreground)
                        .child(div().size(px(6.)).rounded_full().bg(ink(*pv, &t)))
                        .child(pv.label())
                        .child(div().mono().text_color(t.foreground).child(if by_cost { uh::format_eur(f.cost_usd) } else { uh::format_tokens(f.tokens) }))
                }))
                .child(div().mono().text_color(t.faint).child(if by_cost { format!("Σ {}", uh::format_eur(p.cost_usd)) } else { format!("Σ {}", uh::format_tokens(p.tokens)) })),
            None => div().flex().items_center().gap_4().t_xs().text_color(t.muted_foreground).children(Provider::ALL.iter().filter(|pv| r.providers[pv.index()].tokens > 0).map(|pv| {
                div().flex().items_center().gap_1p5().child(div().size(px(6.)).rounded_full().bg(ink(*pv, &t))).child(pv.label())
            })),
        };

        let plot = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(height)
            // grid lines
            .children(ticks.iter().map(|v| {
                let y = if max > 0. { (*v / max) as f32 } else { 0. };
                div().absolute().left_0().right_0().bottom(relative(y)).h(px(1.)).bg(if *v == 0. { a(t.foreground, if t.dark { 0.16 } else { 0.18 }) } else { grid })
            }))
            .child(
                div()
                    .id("usage-chart-cols")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_end()
                    .gap(gap)
                    .children(r.periods.iter().enumerate().map(|(i, p)| {
                        let total = if by_cost { p.cost_usd } else { p.tokens as f64 };
                        let frac = if max > 0. { (total / max) as f32 } else { 0. };
                        let lit = hover == Some(i);
                        let mut col = div().flex().flex_col_reverse().w_full().h(relative(frac.max(0.))).overflow_hidden().rounded_t(px(2.));
                        for pv in Provider::ALL {
                            let v = value(&p.by_provider[pv.index()]);
                            if v > 0. && total > 0. {
                                col = col.child(div().w_full().h(relative((v / total) as f32)).flex_shrink_0().bg(ink(pv, &t)));
                            }
                        }
                        div()
                            .id(("usage-col", i))
                            .flex()
                            .flex_col()
                            .justify_end()
                            .flex_1()
                            .min_w(px(1.))
                            .h_full()
                            .rounded_t(px(2.))
                            .when(lit, |d| d.bg(a(t.foreground, if t.dark { 0.05 } else { 0.04 })))
                            .child(if total > 0. { col.when(hover.is_some() && !lit, |d| d.opacity(0.55)) } else { div().w_full().h(px(2.)).bg(empty_col) })
                            .on_hover(cx.listener(move |ws, on: &bool, _, cx| {
                                if *on {
                                    ws.usage_history.hover = Some(i);
                                } else if ws.usage_history.hover == Some(i) {
                                    ws.usage_history.hover = None;
                                }
                                cx.notify();
                            }))
                    })),
            );
        let axis = div().relative().w(rems(3.75)).flex_shrink_0().h(height).children(ticks.iter().map(|v| {
            let y = if max > 0. { (*v / max) as f32 } else { 0. };
            div().absolute().right(px(8.)).bottom(relative(y)).mb(px(-7.)).mono().t_px(10., 14.).text_color(t.faint).child(fmt_tick(*v))
        }));
        let labels = div().flex().gap(gap).pl(rems(3.75)).children(r.periods.iter().enumerate().map(|(i, _)| {
            let show = i % label_every == 0 || hover == Some(i);
            div()
                .flex_1()
                .min_w(px(1.))
                .relative()
                .h(px(14.))
                .when(show, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .whitespace_nowrap()
                            .mono()
                            .t_px(10., 14.)
                            .text_color(if hover == Some(i) { t.foreground } else { t.faint })
                            .child(r.window.period_label(i)),
                    )
                })
        }));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when(self.usage_history.loading, |d| d.opacity(0.5))
            .child(div().min_h(px(16.)).child(info))
            .child(div().flex().child(axis).child(plot))
            .child(labels)
    }

    fn breakdown_by_model(&self, r: &UsageReport, by_cost: bool, dim: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let mut models: Vec<&uh::ModelTotals> = r.models.iter().collect();
        if !by_cost {
            models.sort_by(|a, b| b.tokens.cmp(&a.tokens).then(b.cost_usd.total_cmp(&a.cost_usd)));
        }
        let peak = models.iter().map(|m| if by_cost { m.cost_usd } else { m.tokens as f64 }).fold(0., f64::max);
        let head = |s: &str| div().mono().t_px(11.5, 15.).font_weight(FontWeight::MEDIUM).text_color(t.faint).child(s.to_uppercase());
        let mut card = surface_card(&t).child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .px_4()
                .h_9()
                .border_b_1()
                .border_color(a(t.border, 0.8))
                .child(div().w(px(18.)).child(head("#")))
                .child(div().flex_1().child(head(tr!("Modell", "Model"))))
                .child(div().w(rems(6.)).flex().justify_end().child(head(tr!("Kosten", "Cost"))))
                .when(!self.narrow, |d| d.child(div().w(rems(4.5)).flex().justify_end().child(head(tr!("Anteil", "Share")))))
                .child(div().w(rems(4.5)).flex().justify_end().child(head("Tokens"))),
        );
        if models.is_empty() {
            card = card.child(div().py_6().flex().justify_center().t_sm().text_color(t.muted_foreground).child(tr!("Keine Aktivität in diesem Zeitraum.", "No activity in this period.")));
        }
        for (i, m) in models.iter().enumerate() {
            let v = if by_cost { m.cost_usd } else { m.tokens as f64 };
            let share = if by_cost { (!m.cost_unknown()).then_some(m.cost_share) } else { Some(m.token_share) };
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_4()
                    .py_2p5()
                    .when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.6)))
                    .t_sm()
                    .when(dim, |d| d.opacity(0.4))
                    .child(div().w(px(18.)).mono().t_xs().text_color(t.faint).child((i + 1).to_string()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(div().flex().items_center().gap_2().child(provider_icon_for(m.provider.id(), &self.settings).size_3p5().flex_shrink_0()).child(div().truncate().child(m.model.clone())))
                            .when(v > 0. && peak > 0., |d| {
                                d.child(div().max_w(rems(12.)).h(px(2.)).child(div().h_full().rounded_full().w(relative(((v / peak) as f32).max(0.04))).bg(ink(m.provider, &t))))
                            }),
                    )
                    .child(
                        div()
                            .w(rems(6.))
                            .flex()
                            .justify_end()
                            .mono()
                            .child(if m.cost_unknown() { div().t_xs().text_color(t.muted_foreground).child(tr!("ohne Preis", "unpriced")) } else { div().text_color(t.foreground).child(uh::format_eur(m.cost_usd)) }),
                    )
                    .when(!self.narrow, |d| d.child(div().w(rems(4.5)).flex().justify_end().mono().text_color(t.muted_foreground).child(share.map(uh::format_percent).unwrap_or_default())))
                    .child(div().w(rems(4.5)).flex().justify_end().mono().text_color(t.muted_foreground).child(uh::format_tokens(m.tokens))),
            );
        }
        card
    }

    fn breakdown_by_time(&self, r: &UsageReport, dim: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let active: Vec<Provider> = Provider::ALL.into_iter().filter(|p| r.providers[p.index()].tokens > 0 || r.providers[p.index()].cost_usd > 0.).collect();
        let head = |s: &str| div().mono().t_px(11.5, 15.).font_weight(FontWeight::MEDIUM).text_color(t.faint).child(s.to_uppercase());
        let hourly = r.window.hourly.is_some();
        let mut card = surface_card(&t).child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .px_4()
                .h_9()
                .border_b_1()
                .border_color(a(t.border, 0.8))
                .child(div().flex_1().child(head(if hourly { tr!("Stunde", "Hour") } else { tr!("Tag", "Day") })))
                .children(active.iter().map(|p| div().w(rems(6.5)).flex().justify_end().child(head(p.label()))))
                .child(div().w(rems(6.)).flex().justify_end().child(head(tr!("Gesamt", "Total"))))
                .child(div().w(rems(4.5)).flex().justify_end().child(head("Tokens"))),
        );
        let rows: Vec<(usize, &uh::PeriodTotals)> = r.periods.iter().enumerate().filter(|(_, p)| p.tokens > 0 || p.cost_usd > 0.).collect();
        if rows.is_empty() {
            card = card.child(div().py_6().flex().justify_center().t_sm().text_color(t.muted_foreground).child(tr!("Keine Aktivität in diesem Zeitraum.", "No activity in this period.")));
        }
        for (n, (i, p)) in rows.into_iter().rev().enumerate() {
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_4()
                    .py_2()
                    .when(n > 0, |d| d.border_t_1().border_color(a(t.border, 0.6)))
                    .t_sm()
                    .when(dim, |d| d.opacity(0.4))
                    .child(div().flex_1().mono().text_color(t.foreground).child(r.window.period_label(i)))
                    .children(active.iter().map(|pv| div().w(rems(6.5)).flex().justify_end().mono().text_color(t.muted_foreground).child(uh::format_eur(p.by_provider[pv.index()].cost_usd))))
                    .child(div().w(rems(6.)).flex().justify_end().mono().text_color(t.foreground).child(uh::format_eur(p.cost_usd)))
                    .child(div().w(rems(4.5)).flex().justify_end().mono().text_color(t.muted_foreground).child(uh::format_tokens(p.tokens))),
            );
        }
        card
    }
}

/// UsageShareBar: a caps label, one bar split by ink level, and a legend with figures and shares.
fn share_bar(label: &str, segs: &[(&str, f64, Hsla)], money: bool, dim: bool, t: &Tokens) -> Div {
    let total: f64 = segs.iter().map(|s| s.1).sum();
    let fmt = |v: f64| if money { uh::format_eur(v) } else { uh::format_tokens(v.round() as u64) };
    let mut bar = div().flex().h(px(6.)).w_full().gap(px(2.)).overflow_hidden();
    for (_, v, c) in segs.iter().filter(|s| s.1 > 0.) {
        bar = bar.child(div().h_full().rounded(px(1.)).flex_shrink_0().w(relative((*v / total.max(1e-12)) as f32)).bg(*c));
    }
    div()
        .flex()
        .flex_col()
        .gap_3()
        .flex_1()
        .min_w_0()
        .child(caps(label, t))
        .child(bar.when(dim, |d| d.opacity(0.4)))
        .child(div().flex().flex_wrap().gap_x_4().gap_y_1p5().t_xs().children(segs.iter().filter(|s| s.1 > 0.).map(|(l, v, c)| {
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(div().size(px(6.)).rounded(px(1.)).bg(*c))
                .child(div().text_color(t.muted_foreground).child(l.to_string()))
                .child(div().mono().text_color(t.foreground).child(fmt(*v)))
                .child(div().mono().text_color(t.faint).child(uh::format_percent(if total > 0. { v / total } else { 0. })))
        })))
}
