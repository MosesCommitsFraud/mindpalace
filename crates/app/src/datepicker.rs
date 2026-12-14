//! DatePicker.tsx: a trigger that shows the date the way the app writes it, and a popover with quick picks,
//! a Monday-first month grid and optionally a time.

use crate::select::{Trigger, dropdown_surface};
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use chrono::{Datelike, Duration as Days, NaiveDate};
use gpui_kit::component::popover::Popover;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::time;
use std::rc::Rc;

fn weekdays() -> [&'static str; 7] {
    tr!(["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"], ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"])
}

fn parse(v: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(v.get(..10)?, "%Y-%m-%d").ok()
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

fn next_weekday(wd: u32) -> NaiveDate {
    // the next given weekday (0 = Monday), at least tomorrow
    let t = today();
    let cur = t.weekday().num_days_from_monday();
    let diff = ((wd + 7 - cur) % 7).max(1) as i64;
    let diff = if diff == 0 { 7 } else { diff };
    t + Days::days(diff)
}

type OnChange = Rc<dyn Fn(&mut Workspace, String, &mut Context<Workspace>)>;

fn apply(ws: &WeakEntity<Workspace>, f: &OnChange, v: String, cx: &mut App) {
    let f = f.clone();
    ws.update(cx, |ws, cx| {
        f(ws, v, cx);
        cx.notify();
    })
    .ok();
}

/// `value` is "YYYY-MM-DD", or "YYYY-MM-DDTHH:MM" with `with_time`; "" = none. `on_change` gets the new value.
pub fn date_picker(
    id: &str,
    value: &str,
    with_time: bool,
    placeholder: &'static str,
    width: Rems,
    on_change: impl Fn(&mut Workspace, String, &mut Context<Workspace>) + 'static,
    ws: &Workspace,
    cx: &mut Context<Workspace>,
) -> Popover {
    let t = cx.tokens().clone();
    let date = parse(value);
    let time_s = if with_time { value.get(11..16).filter(|s| s.len() == 5).unwrap_or("09:00").to_string() } else { String::new() };
    let on_change: OnChange = Rc::new(on_change);
    let key = id.to_string();
    let shown = date.unwrap_or_else(today);
    let (cy, cm) = ws.picker_cursor.get(&key).copied().unwrap_or((shown.year(), shown.month0()));

    // trigger
    let hover = if t.dark { a(t.foreground, 0.07) } else { t.accent };
    let clear = on_change.clone();
    let trigger = div()
        .id(SharedString::from(format!("{id}-t")))
        .flex()
        .h(rems(1.75))
        .w(width)
        .min_w_0()
        .flex_shrink_0()
        .cursor_pointer()
        .items_center()
        .gap_2()
        .px(rems(0.625))
        .rounded_control()
        .border_1()
        .border_color(t.border)
        .bg(if t.dark { a(t.foreground, 0.035) } else { t.card })
        .t_sm()
        .hover(move |s| s.bg(hover))
        .child(lucide("calendar").size_3p5().flex_shrink_0().text_color(t.muted_foreground))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .when(date.is_none(), |d| d.text_color(t.muted_foreground))
                .child(match date {
                    Some(d) => time::picker_label(d, with_time.then_some(time_s.as_str())),
                    None => placeholder.to_string(),
                }),
        )
        .when(date.is_some(), |d| {
            d.child(
                div()
                    .id(SharedString::from(format!("{id}-x")))
                    .flex()
                    .size_4()
                    .mr(px(-4.))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .text_color(t.muted_foreground)
                    .hover(|s| s.bg(gpui_kit::transparent_black()))
                    .child(lucide("x").size_3())
                    .on_click(cx.listener(move |ws, _, _, cx| {
                        cx.stop_propagation();
                        clear(ws, String::new(), cx);
                        cx.notify();
                    })),
            )
        });

    let ws_handle = cx.entity().downgrade();
    let ws_open = ws_handle.clone();
    let key_open = key.clone();
    let tokens = t.clone();
    Popover::new(SharedString::from(id.to_string()))
        .on_open_change(move |open, _, cx| {
            if *open {
                let k = key_open.clone();
                ws_open
                    .update(cx, |ws, cx| {
                        ws.picker_cursor.insert(k, (shown.year(), shown.month0()));
                        cx.notify();
                    })
                    .ok();
            }
        })
        .trigger(Trigger::new(trigger))
        .p_0()
        .border_0()
        .bg(transparent_black())
        .shadow(vec![])
        .content(move |_state, _window, cx| {
            let t = tokens.clone();
            let today_d = today();
            let with_t = |d: NaiveDate| if with_time { format!("{}T{}", d.format("%Y-%m-%d"), time_s) } else { d.format("%Y-%m-%d").to_string() };
            let quick = [(tr!("Heute", "Today"), today_d), (tr!("Morgen", "Tomorrow"), today_d + Days::days(1)), (tr!("Nächster Montag", "Next Monday"), next_weekday(0)), (tr!("In einer Woche", "In a week"), today_d + Days::days(7))];
            let quick_el = div().grid().grid_cols(2).gap_1().children(quick.iter().enumerate().map(|(i, (label, d))| {
                let sel = date == Some(*d);
                let (v, f, w) = (with_t(*d), on_change.clone(), ws_handle.clone());
                let hover = t.accent;
                div()
                    .id(("quick", i))
                    .flex()
                    .h_7()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .t_xs()
                    .medium()
                    .text_color(if sel { t.foreground } else { t.muted_foreground })
                    .when(sel, |d| d.bg(t.secondary))
                    .hover(move |s| s.bg(hover))
                    .child(label.to_string())
                    .child(div().ml_auto().text_size(px(11.)).opacity(0.6).child(time::weekday_short(*d)))
                    .on_click(cx.listener(move |state, _, window, cx| {
                        state.dismiss(window, cx);
                        apply(&w, &f, v.clone(), cx);
                    }))
            }));
            let nav = |dir: i32, icon: &'static str, k: String, ws: WeakEntity<Workspace>| {
                let hover = t.accent;
                div()
                    .id(icon)
                    .flex()
                    .size_6()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(t.muted_foreground)
                    .hover(move |s| s.bg(hover))
                    .child(lucide(icon).size_3p5())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let k = k.clone();
                        ws.update(cx, |ws, cx| {
                            let (y, m) = ws.picker_cursor.get(&k).copied().unwrap_or((cy, cm));
                            let total = y * 12 + m as i32 + dir;
                            ws.picker_cursor.insert(k, (total.div_euclid(12), total.rem_euclid(12) as u32));
                            cx.notify();
                        })
                        .ok();
                    }))
            };
            let header = div()
                .flex()
                .items_center()
                .justify_between()
                .px_1()
                .child(div().t_sm().medium().child(time::month_label(cy, cm)))
                .child(div().flex().gap_0p5().child(nav(-1, "chevron-left", key.clone(), ws_handle.clone())).child(nav(1, "chevron-right", key.clone(), ws_handle.clone())));
            let grid = div()
                .grid()
                .grid_cols(7)
                .gap_y_0p5()
                .children(weekdays().into_iter().map(|w| div().flex().justify_center().pb_1().mono().text_size(px(10.5)).text_color(t.faint).child(w.to_uppercase())))
                .children(time::month_grid(cy, cm).into_iter().enumerate().map(|(i, d)| {
                    let in_month = d.month0() == cm;
                    let sel = date == Some(d);
                    let is_today = d == today_d;
                    let (v, f, w) = (with_t(d), on_change.clone(), ws_handle.clone());
                    let hover = t.accent;
                    div()
                        .id(("day", i))
                        .mx_auto()
                        .flex()
                        .size_8()
                        .items_center()
                        .justify_center()
                        .rounded_control()
                        .cursor_pointer()
                        .mono()
                        .t_px(12., 16.)
                        .when(!in_month, |d| d.text_color(a(t.muted_foreground, 0.5)))
                        .when(in_month && !sel, |d| d.hover(move |s| s.bg(hover)))
                        // today: a lit dot under the number (Hex)
                        .when(is_today && !sel, |d| {
                            let d = d.relative().text_color(t.foreground);
                            // plain style: a hairline ring instead of the dot
                            if crate::dotscope::enabled() {
                                d.child(div().absolute().bottom(px(3.)).left_0().right_0().flex().justify_center().child(lit_dot(true, 3., &t)))
                            } else {
                                d.medium().border_1().border_color(a(t.foreground, 0.35))
                            }
                        })
                        .when(sel, |d| d.bg(t.primary).text_color(t.primary_foreground).medium())
                        .child(d.day().to_string())
                        .on_click(cx.listener(move |state, _, window, cx| {
                            if !with_time {
                                state.dismiss(window, cx);
                            }
                            apply(&w, &f, v.clone(), cx);
                        }))
                }));
            let mut body = dropdown_surface(&t).w(rems(17.)).p_2().gap_2().child(quick_el).child(div().h_px().bg(t.border)).child(header).child(grid);
            if with_time {
                // time in 15-minute steps around the usual day
                let times: Vec<String> = (6 * 4..23 * 4).map(|q| format!("{:02}:{:02}", q / 4, (q % 4) * 15)).collect();
                let cur = time_s.clone();
                let base = date.unwrap_or(today_d);
                body = body.child(div().h_px().bg(t.border)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_1()
                        .child(caps(tr!("Uhrzeit", "Time"), &t))
                        .child(
                            div().id("times").flex_1().h(rems(6.5)).overflow_y_scroll().rounded_md().border_1().border_color(t.border).children(times.into_iter().enumerate().map(|(i, tm)| {
                                let sel = tm == cur;
                                let (v, f, w) = (format!("{}T{tm}", base.format("%Y-%m-%d")), on_change.clone(), ws_handle.clone());
                                let hover = t.accent;
                                div()
                                    .id(("time", i))
                                    .px_2()
                                    .py_0p5()
                                    .cursor_pointer()
                                    .t_sm()
                                    .when(sel, |d| d.bg(t.secondary).medium())
                                    .hover(move |s| s.bg(hover))
                                    .child(tm)
                                    .on_click(cx.listener(move |_, _, _, cx| apply(&w, &f, v.clone(), cx)))
                            })),
                        )
                        .child(
                            button("picker-done", BtnVariant::Primary, BtnSize::Xs, cx)
                                .child(tr!("Fertig", "Done"))
                                .on_click(cx.listener(|state, _, window, cx| state.dismiss(window, cx))),
                        ),
                );
            }
            body
        })
}
