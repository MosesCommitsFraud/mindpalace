//! "Fragen" (ChatView.tsx): chat list on the left, the thread on the right, DevBench composer at the bottom.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::{ChatMessage, ChatThread};
use mindpalace_core::time;

const SUGGESTIONS: [&str; 4] = ["Was ist diese Woche offen?", "Fasse die letzten Gedanken zusammen", "Wer hat was bis Freitag?", "Was ist dringend oder überfällig?"];
/// Below this width the chat list folds away.
const LIST_BREAKPOINT: f32 = 820.;
/// --chat-content-max-width
const CHAT_MAX: f32 = 46.;

fn day_group(at: i64) -> &'static str {
    let days = (time::now_ms() - at) / 86_400_000;
    match days {
        d if d <= 0 => "Heute",
        1 => "Gestern",
        d if d < 7 => "Letzte 7 Tage",
        d if d < 30 => "Letzte 30 Tage",
        _ => "Älter",
    }
}

/// format.ts relativeTime.
fn relative_time(ts: i64) -> String {
    let m = ((time::now_ms() - ts) as f64 / 60000.).round() as i64;
    if m < 1 {
        return "gerade eben".into();
    }
    if m < 60 {
        return format!("vor {m} Min.");
    }
    let h = (m as f64 / 60.).round() as i64;
    if h < 24 {
        return format!("vor {h} Std.");
    }
    format!("vor {} T.", (h as f64 / 24.).round() as i64)
}

/// DevBench EffortGlyph: rising 2px bars on whole pixels, filled up to the current level.
pub fn effort_glyph(count: usize, filled: usize, color: Hsla) -> Div {
    let height = 14.;
    let max_bar = height - 2.;
    let step = (max_bar / 2. / (count.max(2) - 1) as f32).round().max(1.);
    let width = 4. * count as f32 - 2.;
    let mut d = div().relative().flex_shrink_0().w(px(width)).h(px(height));
    for i in 0..count {
        let h = max_bar - (count - 1 - i) as f32 * step;
        d = d.child(div().absolute().left(px(i as f32 * 4.)).top(px(max_bar - h)).w(px(2.)).h(px(h)).bg(a(color, if i < filled { 1. } else { 0.4 })));
    }
    d
}

impl Workspace {
    fn current_chat(&self) -> Option<&ChatThread> {
        self.current_chat.as_deref().and_then(|id| self.chats.chats.iter().find(|c| c.id == id))
    }

    /// Name of the model a chat or the composer uses (ChatModelPicker modelName).
    fn chat_model_name(&self, provider: &str, model: Option<&str>) -> String {
        match model.filter(|m| !m.is_empty()) {
            Some(m) => m.to_string(),
            None => match provider {
                "codex" => "CLI-Standard".into(),
                "local" => {
                    let m = self.settings.local_model();
                    if m.is_empty() { "Server-Standard".into() } else { m.to_string() }
                }
                _ => {
                    let q = self.settings.provider("claude").model_quick;
                    if q.is_empty() { "Standard".into() } else { q }
                }
            },
        }
    }

    pub fn render_chat(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let docked = self.main_width >= LIST_BREAKPOINT;
        let chat = self.current_chat().cloned();
        let _ = window;
        div()
            .relative()
            .flex()
            .min_w_0()
            .flex_1()
            .bg(t.background)
            .when(docked, |d| d.child(self.chat_list(cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .flex_1()
                    .child(self.chat_header(chat.as_ref(), cx))
                    .child(
                        div()
                            .id("chat-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .map(|d| match &chat {
                                None => d.child(self.empty_chat(cx)),
                                Some(c) => d.child(
                                    div()
                                        .mx_auto()
                                        .flex()
                                        .flex_col()
                                        .w_full()
                                        .max_w(rems(CHAT_MAX))
                                        .gap_4()
                                        .px_5()
                                        .pt_6()
                                        .pb_10()
                                        .children(c.messages.iter().map(|m| self.chat_message(m, cx))),
                                ),
                            }),
                    )
                    .child(div().flex_shrink_0().px_5().pb_4().child(self.chat_composer(cx))),
            )
            .into_any_element()
    }

    fn chat_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let mut groups: Vec<(&'static str, Vec<&ChatThread>)> = vec![];
        let mut chats: Vec<&ChatThread> = self.chats.chats.iter().collect();
        chats.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        for c in chats {
            let label = day_group(c.updated_at);
            match groups.iter_mut().find(|(l, _)| *l == label) {
                Some((_, v)) => v.push(c),
                None => groups.push((label, vec![c])),
            }
        }
        let hover = t.sidebar_row_hover;
        div()
            .flex()
            .flex_col()
            .h_full()
            .w_72()
            .flex_shrink_0()
            .border_r_1()
            .border_color(a(t.sidebar_border, 0.7))
            .bg(t.sidebar)
            .text_color(t.sidebar_foreground)
            .child(
                div()
                    .flex()
                    .h(px(40.))
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .pl_4()
                    .pr_2()
                    .window_control_area(WindowControlArea::Drag)
                    .child(div().min_w_0().flex_1().truncate().t_sm().semibold().child("Fragen"))
                    .child(
                        button("new-chat", BtnVariant::GhostMuted, BtnSize::IconSm, cx)
                            .child(lucide("square-pen").size_4())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.current_chat = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div().px_2().pb_2().child(
                    div()
                        .flex()
                        .h_8()
                        .items_center()
                        .gap_2()
                        .rounded_control()
                        .bg(t.sidebar_control_surface)
                        .px_2()
                        .t_sm()
                        .text_color(t.sidebar_muted_foreground)
                        .child(lucide("search").size_3p5().flex_shrink_0())
                        .child("Chats durchsuchen"),
                ),
            )
            .child(
                div()
                    .id("chat-list")
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .flex_1()
                    .overflow_y_scroll()
                    .px_2()
                    .pb_3()
                    .when(self.chats.chats.is_empty(), |d| {
                        d.child(div().px_2().py_3().t_xs().text_color(t.sidebar_muted_foreground).child("Noch keine Chats. Stell rechts deine erste Frage."))
                    })
                    .children(groups.into_iter().map(|(label, items)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .pb_2()
                            .child(div().px_2().pt_2().pb_1().t_xs().medium().text_color(t.sidebar_muted_foreground).child(label))
                            .children(items.into_iter().map(|c| {
                                let active = self.current_chat.as_deref() == Some(c.id.as_str());
                                let last = c.messages.iter().rev().find(|m| m.role == "assistant" && m.error != Some(true));
                                let provider = last.and_then(|m| m.provider.clone()).or(c.provider.clone()).unwrap_or_else(|| self.settings.active_provider().to_string());
                                let model = self.chat_model_name(&provider, last.and_then(|m| m.model.as_deref()).or(c.model.as_deref()));
                                let questions = c.messages.iter().filter(|m| m.role == "user").count();
                                let id = c.id.clone();
                                div()
                                    .id(SharedString::from(format!("chat-{}", c.id)))
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .cursor_pointer()
                                    .rounded_control()
                                    .px(px(8.5 - 1.))
                                    .py(px(6.375 - 1.))
                                    .border_1()
                                    .border_color(transparent_black())
                                    .map(|d| if active { d.bg(t.sidebar_row_active).shadow_xs5().border_color(a(t.sidebar_border, 0.7)) } else { d.hover(move |s| s.bg(hover)) })
                                    .child(
                                        div()
                                            .flex()
                                            .min_w_0()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .flex_1()
                                                    .truncate()
                                                    .t_sm()
                                                    .map(|d| if active { d.medium().text_color(t.sidebar_foreground) } else { d.text_color(a(t.sidebar_foreground, 0.9)) })
                                                    .child(c.title.clone()),
                                            )
                                            .child(div().flex_shrink_0().text_size(rems(0.6875)).text_color(t.sidebar_muted_foreground).child(relative_time(c.updated_at))),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .min_w_0()
                                            .items_center()
                                            .gap_1p5()
                                            .t_xs()
                                            .text_color(t.sidebar_muted_foreground)
                                            .child(provider_icon_for(&provider, &self.settings).size_3())
                                            .child(div().min_w_0().truncate().child(model))
                                            .child(div().ml_auto().flex_shrink_0().child(format!("{questions} {}", if questions == 1 { "Frage" } else { "Fragen" }))),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.current_chat = Some(id.clone());
                                        cx.notify();
                                    }))
                            }))
                    })),
            )
    }

    fn chat_header(&self, chat: Option<&ChatThread>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        div()
            .flex()
            .h(px(40.))
            .min_w_0()
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .pl_2()
            .t_sm()
            .window_control_area(WindowControlArea::Drag)
            .child(self.nav_controls(cx))
            .child(div().pl_2().text_color(t.muted_foreground).child("Fragen"))
            .child(div().text_color(a(t.muted_foreground, 0.6)).child("/"))
            .child(div().min_w_0().truncate().medium().text_color(t.foreground).child(chat.map(|c| c.title.clone()).unwrap_or_else(|| "Neuer Chat".into())))
            .when(chat.is_some(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_0p5()
                        .child(button("chat-rename", BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("pencil").size_3p5()))
                        .child(button("chat-delete", BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("trash").size_3p5())),
                )
            })
            .child(div().flex_1().h_full())
            .child(crate::workspace::window_controls(false, &t))
    }

    fn empty_chat(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let count = self.data.entries.iter().filter(|e| !e.archived).count();
        div()
            .mx_auto()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .max_w(rems(CHAT_MAX))
            .items_center()
            .justify_center()
            .px_5()
            .pb_10()
            .child(div().w_full().text_center().text_size(rems(1.875)).line_height(rems(2.25)).text_color(t.foreground).child("Was möchtest du wissen?"))
            .child(
                div()
                    .mt_2()
                    .text_center()
                    .t_sm()
                    .text_color(t.muted_foreground)
                    .child(format!("Fragen über alle {count} Einträge – offene Aufgaben, Termine, Bearbeiter, Zusammenfassungen.")),
            )
            .child(div().mt_6().flex().flex_wrap().justify_center().gap_2().children(SUGGESTIONS.iter().enumerate().map(|(i, s)| {
                button(("suggest", i), BtnVariant::Outline, BtnSize::Sm, cx).rounded_full().font_weight(FontWeight::NORMAL).child(*s)
            })))
    }

    fn chat_message(&self, m: &ChatMessage, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        if m.role == "user" {
            let surface = over(crate::theme::mix_srgb(c_of(t.border), 0.55, c_of(t.accent)).into(), t.background);
            return div()
                .flex()
                .flex_col()
                .items_end()
                .gap_1()
                .child(div().max_w(relative(0.8)).min_w_0().rounded_2xl().bg(surface).p_3().t_sm().child(m.text.clone()))
                .into_any_element();
        }
        if m.error == Some(true) {
            return div()
                .flex()
                .items_start()
                .gap_2()
                .rounded_xl()
                .border_1()
                .border_color(a(t.destructive, 0.25))
                .bg(over(a(t.destructive, 0.06), t.background))
                .px(rems(0.875))
                .py_2p5()
                .t_sm()
                .child(lucide("triangle-alert").size_4().mt_0p5().flex_shrink_0().text_color(t.destructive))
                .child(div().min_w_0().flex_1().child(m.text.clone()))
                .into_any_element();
        }
        let meta = format!(
            "{}{}{}",
            m.provider.as_deref().map(|p| format!("{}  ", self.chat_model_name(p, m.model.as_deref()))).unwrap_or_default(),
            m.duration_ms.map(|d| format!("{} s  ", (d / 1000).max(1))).unwrap_or_default(),
            time::format_date_time(m.at)
        );
        div()
            .min_w_0()
            .px_1()
            .py_0p5()
            .child(div().t_sm().line_height(rems(0.875 * 1.625)).child(TextView::markdown(SharedString::from(format!("md-{}", m.id)), m.text.clone())))
            .child(
                div()
                    .mt_1p5()
                    .flex()
                    .items_center()
                    .gap_0p5()
                    .text_color(t.muted_foreground)
                    .child(button(SharedString::from(format!("copy-{}", m.id)), BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("copy").size_3p5()))
                    .child(button(SharedString::from(format!("save-{}", m.id)), BtnVariant::GhostMuted, BtnSize::Xs, cx).child(lucide("lightbulb").size_3p5()).child("Als Gedanke speichern"))
                    .child(div().ml_auto().t_xs().child(meta)),
            )
            .into_any_element()
    }

    fn chat_composer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let empty = self.chat_composer.read(cx).value().trim().is_empty();
        let outline = if t.dark { a(gpui_kit::white(), 0.05) } else { hsla(0., 0., 0., 0.08) };
        let surface = over(a(t.card, 0.8), t.background);
        let provider = self.settings.active_provider().to_string();
        let name = self.chat_model_name(&provider, None);
        let glyph = self.effort_glyph_for(&provider);
        let hover = t.accent;
        div()
            .mx_auto()
            .w_full()
            .min_w_0()
            .max_w(rems(CHAT_MAX))
            .child(
                div()
                    .relative()
                    .w_full()
                    .rounded_2xl()
                    .bg(surface)
                    .border_1()
                    .border_color(outline)
                    .shadow_xs5()
                    .child(
                        div().px(r(1.) - px(9.)).pt(r(1.) - px(3.) + r(0.875 * 0.1875)).pb(r(0.5)).child(
                            div()
                                .min_h(r(0.875 * 1.625 * 2.) - r(0.875 * 0.1875) + px(2.))
                                .child(Textarea::new(&self.chat_composer).appearance(false).with_size(Size::Size(px(crate::REM)))),
                        ),
                    )
                    .child(
                        div().flex().min_w_0().items_center().px(r(0.5) - px(1.)).pb(r(0.5) - px(1.)).child(
                            div()
                                .flex()
                                .min_w_0()
                                .flex_1()
                                .items_center()
                                .justify_end()
                                .gap_2()
                                .child(
                                    div().mr_auto().flex().min_w_0().items_center().gap_0p5().child(
                                        div()
                                            .id("model-trigger")
                                            .flex()
                                            .h_7()
                                            .min_w_0()
                                            .max_w(rems(18.))
                                            .cursor_pointer()
                                            .items_center()
                                            .gap_1p5()
                                            .px_2()
                                            .rounded_control()
                                            .t_sm()
                                            .medium()
                                            .text_color(a(t.foreground, 0.8))
                                            .hover(move |s| s.bg(hover))
                                            .child(provider_icon_for(&provider, &self.settings).size_4())
                                            .child(div().min_w_0().truncate().child(name))
                                            .when_some(glyph, |d, (count, filled)| d.child(div().ml(px(-2.)).child(effort_glyph(count, filled, t.muted_foreground))))
                                            .child(lucide("chevron-down").size_3p5().text_color(a(t.foreground, 0.7))),
                                    ),
                                )
                                .child(button("chat-mic", BtnVariant::GhostMuted, BtnSize::IconSm, cx).child(lucide("mic").size_4()))
                                .child({
                                    let (bg, fg) = if !empty { (t.primary, t.primary_foreground) } else { (a(t.foreground, 0.12), t.muted_foreground) };
                                    div()
                                        .id("chat-send")
                                        .flex()
                                        .size_8()
                                        .flex_shrink_0()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .bg(bg)
                                        .when(!empty, |d| d.cursor_pointer().shadow_xs5())
                                        .child(gpui_kit::component::Icon::empty().data(crate::main_view::SEND_SVG).size(px(14.)).text_color(fg))
                                }),
                        ),
                    ),
            )
            .child(
                div()
                    .mt_1p5()
                    .text_center()
                    .text_size(rems(0.6875))
                    .text_color(a(t.muted_foreground, 0.8))
                    .child("Antworten basieren nur auf deinen Einträgen. Quellen anklicken, um zum Eintrag zu springen."),
            )
    }

    /// Effort bars for the composer's model trigger: local models from the measured levels cache
    /// (%APPDATA%\Mindpalace\model-caps\efforts.json), default level filled.
    fn effort_glyph_for(&self, provider: &str) -> Option<(usize, usize)> {
        if provider != "local" {
            return None;
        }
        let file = mindpalace_core::settings::user_data_dir().join("model-caps").join("efforts.json");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        let key = format!("{}|{}", self.settings.local_base_url(), self.settings.local_model());
        let e = v.get(&key)?;
        let levels: Vec<&str> = e.get("efforts")?.as_array()?.iter().filter_map(|x| x.as_str()).collect();
        let default = e.get("default").and_then(|d| d.as_str()).unwrap_or("");
        let pos = levels.iter().position(|l| *l == default).map(|p| p + 1).unwrap_or(levels.len());
        (!levels.is_empty()).then_some((levels.len(), pos))
    }
}

fn c_of(h: Hsla) -> crate::theme::C {
    let r = Rgba::from(h);
    crate::theme::C { r: r.r, g: r.g, b: r.b, a: r.a }
}
