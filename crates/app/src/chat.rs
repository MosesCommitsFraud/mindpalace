//! "Fragen" (ChatView.tsx): chat list on the left, the thread on the right, DevBench composer at the bottom.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::chat::{self, Block};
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
                                Some(c) => {
                                    let working = self.chat_ui.pending.as_ref().filter(|(id, _)| *id == c.id).map(|(_, at)| at.elapsed().as_secs());
                                    let messages: Vec<AnyElement> = c.messages.iter().map(|m| self.chat_message(m, c, cx)).collect();
                                    d.child(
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
                                            .children(messages)
                                            .when_some(working, |d, secs| d.child(working_row(secs, &t))),
                                    )
                                }
                            }),
                    )
                    .child(div().flex_shrink_0().px_5().pb_4().child(self.chat_composer(cx))),
            )
            .into_any_element()
    }

    fn chat_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let mut groups: Vec<(&'static str, Vec<&ChatThread>)> = vec![];
        let q = self.chat_ui.list_query.trim().to_lowercase();
        let mut chats: Vec<&ChatThread> = self
            .chats
            .chats
            .iter()
            .filter(|c| q.is_empty() || c.title.to_lowercase().contains(&q) || c.messages.iter().any(|m| m.text.to_lowercase().contains(&q)))
            .collect();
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
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.current_chat = None;
                                this.chat_ui.rename = None;
                                this.chat_ui.provider = None;
                                this.chat_composer.update(cx, |s, cx| s.focus(window, cx));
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
                        .child(div().min_w_0().flex_1().child(Input::new(&self.chat_ui.list_search).appearance(false).px_0().t_sm())),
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
                                let busy = self.chat_ui.pending.as_ref().is_some_and(|(id, _)| *id == c.id);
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
                                    // Linear-style selection like the main sidebar: a flat tint
                                    .map(|d| if active { d.bg(t.sidebar_row_active) } else { d.hover(move |s| s.bg(hover)) })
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
                                            .child(div().ml_auto().flex_shrink_0().child(if busy { "arbeitet …".to_string() } else { format!("{questions} {}", if questions == 1 { "Frage" } else { "Fragen" }) })),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| this.open_chat(id.clone(), cx)))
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
            .map(|d| match self.chat_ui.rename.as_ref().filter(|(id, _)| chat.is_some_and(|c| c.id == *id)) {
                Some((_, input)) => d.child(
                    div()
                        .w(rems(20.))
                        .min_w_0()
                        .h_7()
                        .flex()
                        .items_center()
                        .rounded_md()
                        .border_1()
                        .border_color(t.ring)
                        .px_2()
                        .child(Input::new(input).appearance(false).px_0().t_sm()),
                ),
                None => d.child(div().min_w_0().truncate().medium().text_color(t.foreground).child(chat.map(|c| c.title.clone()).unwrap_or_else(|| "Neuer Chat".into()))),
            })
            .when_some(chat.map(|c| c.id.clone()), |d, id| {
                d.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_0p5()
                        .child(button("chat-rename", BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("pencil").size_3p5()).on_click(cx.listener(|this, _, window, cx| this.start_rename(window, cx))))
                        .child(button("chat-delete", BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("trash").size_3p5()).on_click(cx.listener(move |this, _, _, cx| this.delete_chat(&id, cx)))),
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
                let q = s.to_string();
                button(("suggest", i), BtnVariant::Outline, BtnSize::Sm, cx).font_weight(FontWeight::NORMAL).text_color(t.muted_foreground).child(*s).on_click(cx.listener(move |this, _, _, cx| this.ask_chat(q.clone(), cx)))
            })))
    }

    fn chat_message(&self, m: &ChatMessage, c: &ChatThread, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        if m.role == "user" {
            let surface = over(crate::theme::mix_srgb(c_of(t.border), 0.55, c_of(t.accent)).into(), t.background);
            let blocks = self.md_blocks(&chat::parse_blocks(&m.text), &format!("u{}", m.id), cx);
            return div()
                .flex()
                .flex_col()
                .items_end()
                .gap_1()
                .child(div().max_w(relative(0.8)).min_w_0().rounded_2xl().bg(surface).p_3().t_sm().flex().flex_col().gap_2().children(blocks))
                .when(m.include_archive == Some(true), |d| {
                    d.child(div().mr_1().flex().items_center().gap_1().t_xs().text_color(t.muted_foreground).child(lucide("archive").size_3()).child("mit Archiv"))
                })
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
        let inline: Vec<String> = chat::inline_citations(&m.text);
        let extra: Vec<String> = m.citations.clone().unwrap_or_default().into_iter().filter(|id| !inline.contains(id)).collect();
        let blocks = self.md_blocks(&chat::parse_blocks(&m.text), &format!("a{}", m.id), cx);
        let sources = if extra.is_empty() {
            None
        } else {
            let md = extra.iter().map(|id| format!("[[{id}]]")).collect::<Vec<_>>().join(" ");
            let line = self.md_inline(&md, &format!("src{}", m.id), cx);
            Some(div().mt_2p5().flex().items_start().gap_3().t_xs().child(div().flex_shrink_0().text_color(t.muted_foreground).child("Quellen")).child(div().min_w_0().flex_1().child(line)))
        };
        let copied = self.chat_ui.copied.as_deref() == Some(m.id.as_str());
        let saved = self.chat_ui.saved.contains(&m.id);
        let (text, mid, cid) = (m.text.clone(), m.id.clone(), c.id.clone());
        let mid2 = m.id.clone();
        div()
            .min_w_0()
            .px_1()
            .py_0p5()
            .child(div().t_sm().line_height(rems(0.875 * 1.625)).flex().flex_col().gap_2().children(blocks))
            .children(sources)
            .child(
                div()
                    .mt_1p5()
                    .flex()
                    .items_center()
                    .gap_0p5()
                    .text_color(t.muted_foreground)
                    .child(
                        button(SharedString::from(format!("copy-{}", m.id)), BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                            .child(lucide(if copied { "check" } else { "copy" }).size_3p5())
                            .on_click(cx.listener(move |this, _, _, cx| this.copy_answer(&text, &mid2, cx))),
                    )
                    .child(
                        button(SharedString::from(format!("save-{}", m.id)), BtnVariant::GhostMuted, BtnSize::Xs, cx)
                            .child(lucide(if saved { "check" } else { "lightbulb" }).size_3p5())
                            .child(if saved { "Gespeichert" } else { "Als Gedanke speichern" })
                            .when(!saved, |b| b.on_click(cx.listener(move |this, _, _, cx| this.save_answer(&cid, &mid, cx)))),
                    )
                    .child(div().ml_auto().t_xs().child(meta)),
            )
            .into_any_element()
    }

    fn chat_composer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let empty = self.chat_composer.read(cx).value().trim().is_empty();
        let outline = if empty { t.border } else { a(t.foreground, if t.dark { 0.2 } else { 0.18 }) };
        let surface = t.card;
        let provider = self.chat_ui.provider.clone().unwrap_or_else(|| self.settings.active_provider().to_string());
        let name = self.chat_model_name(&provider, None);
        let busy = self.chat_ui.pending.is_some();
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
                    .rounded(px(12.))
                    .bg(surface)
                    .border_1()
                    .border_color(outline)
                    .shadow(vec![BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.25 } else { 0.05 }), offset: point(px(0.), px(4.)), blur_radius: px(14.), spread_radius: px(-6.), inset: false }])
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
                                    div().mr_auto().flex().min_w_0().items_center().gap_0p5().child(self.model_menu(
                                        div()
                                            .id("model-trigger")
                                            .flex()
                                            .h(px(28.))
                                            .min_w_0()
                                            .max_w(rems(18.))
                                            .cursor_pointer()
                                            .items_center()
                                            .gap_1p5()
                                            .px_2()
                                            .rounded_control()
                                            .t_sm()
                                            .medium()
                                            .text_color(t.muted_foreground)
                                            .hover(move |s| s.bg(hover))
                                            .child(provider_icon_for(&provider, &self.settings).size_4())
                                            .child(div().min_w_0().truncate().child(name))
                                            .when_some(glyph, |d, (count, filled)| d.child(div().ml(px(-2.)).child(effort_glyph(count, filled, t.muted_foreground))))
                                            .child(lucide("chevron-down").size_3().opacity(0.7)),
                                        cx,
                                    )),
                                )
                                .child(button("chat-mic", BtnVariant::GhostMuted, BtnSize::IconSm, cx).child(lucide("mic").size_4()))
                                .child({
                                    let ready = !empty && !busy;
                                    let (bg, fg) = if ready { (t.primary, t.primary_foreground) } else { (a(t.foreground, 0.08), a(t.muted_foreground, 0.8)) };
                                    let hover = a(t.primary, 0.86);
                                    let glow = a(t.foreground, if t.dark { 0.35 } else { 0.18 });
                                    div()
                                        .id("chat-send")
                                        .flex()
                                        .size(px(30.))
                                        .flex_shrink_0()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(8.))
                                        .bg(bg)
                                        .when(ready, |d| {
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(hover))
                                                .shadow(vec![BoxShadow { color: glow, offset: point(px(0.), px(0.)), blur_radius: px(10.), spread_radius: px(-2.), inset: false }])
                                                .on_click(cx.listener(|this, _, window, cx| this.send_chat(window, cx)))
                                        })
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

/// WorkingRow: "Arbeitet seit … s" with a slow pulse while the answer is on its way.
fn working_row(secs: u64, t: &crate::theme::Tokens) -> impl IntoElement {
    let label = if secs < 60 { format!("Arbeitet seit {secs} s") } else { format!("Arbeitet seit {} min {} s", secs / 60, secs % 60) };
    let fg = t.muted_foreground;
    div()
        .border_b_1()
        .border_color(a(t.border, 0.6))
        .pt_1()
        .pb_2()
        .child(
            div()
                .flex()
                .h_6()
                .items_center()
                .gap_2()
                .px_1()
                .t_sm()
                .text_color(fg)
                .child(div().flex().gap_1().children((0..3usize).map(|i| {
                    div().size(px(5.)).rounded_full().bg(fg).with_animation(("chat-dot", i), Animation::new(std::time::Duration::from_millis(1200)).repeat(), move |d, delta| {
                        let phase = (delta - i as f32 * 0.18).rem_euclid(1.);
                        let v = (phase * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                        d.opacity(0.25 + 0.75 * v)
                    })
                })))
                .child(label),
        )
}

/* ---------------- state, sending, persistence (lib/chat.ts) ---------------- */

/// Chat state that lives beside the chats themselves (chat.ts ChatState).
pub struct ChatUi {
    /// Chat with a request in flight, and when it started.
    pub pending: Option<(String, std::time::Instant)>,
    /// Provider picked in the composer; None = the active provider.
    pub provider: Option<String>,
    pub include_archive: bool,
    /// "Chats durchsuchen" field and its query.
    pub list_search: Entity<InputState>,
    pub list_query: String,
    /// Chat being renamed in the header, with its field.
    pub rename: Option<(String, Entity<InputState>)>,
    /// Answer whose text was just copied ("Kopiert" for 2 s).
    pub copied: Option<String>,
    /// Answers saved as a thought.
    pub saved: std::collections::HashSet<String>,
    subs: Vec<Subscription>,
}

impl ChatUi {
    pub fn new(composer: &Entity<TextareaState>, window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let list_search = cx.new(|cx| InputState::new(window, cx).placeholder("Chats durchsuchen"));
        let send = cx.subscribe_in(composer, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = ev {
                this.send_chat(window, cx);
            }
        });
        let search = cx.subscribe_in(&list_search, window, |this, input, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                this.chat_ui.list_query = input.read(cx).value().to_string();
                cx.notify();
            }
        });
        Self { pending: None, provider: None, include_archive: false, list_search, list_query: String::new(), rename: None, copied: None, saved: Default::default(), subs: vec![send, search] }
    }
}

impl Workspace {
    /// Saves chats.json in the background (chat.ts persist).
    fn persist_chats(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.settings.data_dir() else { return };
        let file = self.chats.clone();
        cx.background_spawn(async move {
            if let Err(e) = chat::save_chats(&dir, &file) {
                eprintln!("[chats] save failed: {e:#}");
            }
        })
        .detach();
    }

    /// Puts a chat at the top of the list (newest first) and saves.
    fn upsert_chat(&mut self, c: ChatThread, cx: &mut Context<Self>) {
        self.chats.chats.retain(|x| x.id != c.id);
        self.chats.chats.insert(0, c);
        self.chats.chats.truncate(chat::MAX_CHATS);
        self.persist_chats(cx);
    }

    /// chat.ts ask: the question goes into the current chat (or a new one), the answer arrives in the background.
    pub fn send_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.chat_composer.read(cx).value().trim().to_string();
        if q.is_empty() || self.chat_ui.pending.is_some() {
            return;
        }
        self.ask_chat(q, cx);
        self.chat_composer.update(cx, |s, cx| s.set_value("", window, cx));
    }

    fn ask_chat(&mut self, q: String, cx: &mut Context<Self>) {
        let include_archive = self.chat_ui.include_archive || chat::mentions_archive(&q);
        let current = self.current_chat().cloned();
        let history: Vec<(String, String)> = current.iter().flat_map(|c| c.messages.iter()).filter(|m| m.error != Some(true)).map(|m| (m.role.clone(), m.text.clone())).collect();
        let pinned: Vec<String> = current.iter().flat_map(|c| c.messages.iter()).flat_map(|m| m.attachments.clone().unwrap_or_default()).collect();
        let provider = self.chat_ui.provider.clone();
        let c = chat::with_question(current.as_ref(), &q, include_archive, vec![], provider.clone());
        let chat_id = c.id.clone();
        self.current_chat = Some(chat_id.clone());
        self.chat_ui.pending = Some((chat_id.clone(), std::time::Instant::now()));
        self.upsert_chat(c, cx);
        cx.notify();
        let settings = self.settings.clone();
        let data = self.data.clone();
        // "Arbeitet seit … s" ticks while the request runs
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                let running = this.update(cx, |this, cx| {
                    cx.notify();
                    this.chat_ui.pending.is_some()
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let reply = cx
                .background_spawn(async move { chat::answer(&settings, &data, &chat::AskInput { question: &q, history, include_archive, pinned, provider }) })
                .await;
            this.update(cx, |this, cx| {
                this.chat_ui.pending = None;
                if let Some(mut c) = this.chats.chats.iter().find(|c| c.id == chat_id).cloned() {
                    c.updated_at = time::now_ms();
                    c.messages.push(reply);
                    this.upsert_chat(c, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn delete_chat(&mut self, id: &str, cx: &mut Context<Self>) {
        self.chats.chats.retain(|c| c.id != id);
        if self.current_chat.as_deref() == Some(id) {
            self.current_chat = None;
        }
        self.chat_ui.rename = None;
        self.persist_chats(cx);
        cx.notify();
    }

    /// Opens a chat; it continues with the model it was started with (chat.ts openChat).
    fn open_chat(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(c) = self.chats.chats.iter().find(|c| c.id == id) {
            self.chat_ui.provider = c.provider.clone();
        }
        self.current_chat = Some(id);
        self.chat_ui.rename = None;
        cx.notify();
    }

    fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.current_chat().cloned() else { return };
        let input = cx.new(|cx| InputState::new(window, cx));
        let title = c.title.clone();
        input.update(cx, |s, cx| {
            s.set_value(title, window, cx);
            s.focus(window, cx);
        });
        let id = c.id.clone();
        let sub = cx.subscribe_in(&input, window, move |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let title = input.read(cx).value().trim().to_string();
                if this.chat_ui.rename.as_ref().is_some_and(|(r, _)| *r == id) {
                    this.chat_ui.rename = None;
                    if let Some(c) = this.chats.chats.iter_mut().find(|c| c.id == id)
                        && !title.is_empty()
                    {
                        c.title = title.chars().take(120).collect();
                    }
                    this.persist_chats(cx);
                    cx.notify();
                }
            }
        });
        self.chat_ui.subs.push(sub);
        self.chat_ui.rename = Some((c.id, input));
        cx.notify();
    }

    /// EntryChip jumpToEntry: open the entry's place (topic, Unsortiert or Archiv) with the entry expanded.
    pub fn jump_to_entry(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(e) = self.data.entries.iter().find(|e| e.id == id) else { return };
        let topic = e.topic_id.clone();
        let d = crate::state::Derived::new(&self.data);
        let archived = e.archived || topic.as_ref().is_some_and(|t| d.archived_topics.contains(t));
        let sel = match (&topic, archived) {
            (_, true) => crate::state::Selection::Archive(topic.as_ref().map(|t| crate::state::Derived::root_of(&self.data, t).to_string())),
            (Some(t), false) => crate::state::Selection::Topic(t.clone()),
            (None, false) => crate::state::Selection::Unsorted,
        };
        if let Some(t) = &topic {
            let mut cur = self.data.topic(t).and_then(|x| x.parent_id.clone());
            while let Some(p) = cur {
                self.ui.tree_open.insert(p.clone());
                cur = self.data.topic(&p).and_then(|x| x.parent_id.clone());
            }
            self.ui.group_open.insert(t.clone());
        }
        self.expanded.insert(id.to_string());
        self.select(sel, cx);
    }

    /// "Als Gedanke speichern": the answer as a thought, linked to its sources (ChatView saveAsThought).
    fn save_answer(&mut self, chat_id: &str, msg_id: &str, cx: &mut Context<Self>) {
        let Some(c) = self.chats.chats.iter().find(|c| c.id == chat_id) else { return };
        let Some(m) = c.messages.iter().find(|m| m.id == msg_id) else { return };
        let q = chat::question_for(c, msg_id);
        let cited = m.citations.clone().unwrap_or_default();
        let titles: std::collections::HashMap<String, String> = self.data.entries.iter().map(|e| (e.id.clone(), e.title.clone())).collect();
        let plain = chat::markdown_to_plain(&m.text, |id| titles.get(id).cloned());
        fn item(l: &str) -> Option<String> {
            if let Some(r) = l.strip_prefix(['-', '*', '•']) {
                return r.starts_with(' ').then(|| r.trim().to_string());
            }
            let n = l.chars().take_while(char::is_ascii_digit).count();
            let r = l[n..].strip_prefix(['.', ')'])?;
            (n > 0 && r.starts_with(' ')).then(|| r.trim().to_string())
        }
        let lines: Vec<&str> = plain.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let bullets: Vec<String> = lines.iter().filter_map(|l| item(l)).collect();
        let body = lines.iter().filter(|l| item(l).is_none()).copied().collect::<Vec<_>>().join("\n");
        let topics: std::collections::HashSet<Option<String>> = cited.iter().map(|id| self.data.entries.iter().find(|e| &e.id == id).and_then(|e| e.topic_id.clone())).collect();
        let topic_id = if topics.len() == 1 { topics.into_iter().next().flatten() } else { None };
        let title = if q.chars().count() > 80 { format!("{} …", q.chars().take(77).collect::<String>()) } else { q.clone() };
        let original = format!("Frage: {q}\n\n{}", m.text);
        let label = format!("„{title}“ angelegt");
        self.commit(
            label,
            move |d| {
                let now = time::now_ms();
                let order = d.entries.iter().filter(|e| e.topic_id == topic_id).map(|e| e.order).fold(f64::INFINITY, f64::min);
                d.entries.push(mindpalace_core::model::Entry {
                    id: mindpalace_core::model::uid(),
                    kind: mindpalace_core::model::EntryKind::Gedanke,
                    title,
                    body,
                    bullets,
                    topic_id,
                    original,
                    links: cited,
                    created_at: now,
                    updated_at: now,
                    order: if order.is_finite() { order - 1. } else { 0. },
                    ..Default::default()
                });
            },
            cx,
        );
        self.chat_ui.saved.insert(msg_id.to_string());
    }

    fn copy_answer(&mut self, text: &str, msg_id: &str, cx: &mut Context<Self>) {
        let titles: std::collections::HashMap<String, String> = self.data.entries.iter().map(|e| (e.id.clone(), e.title.clone())).collect();
        cx.write_to_clipboard(ClipboardItem::new_string(chat::markdown_to_plain(text, |id| titles.get(id).cloned())));
        self.chat_ui.copied = Some(msg_id.to_string());
        let id = msg_id.to_string();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            this.update(cx, |this, cx| {
                if this.chat_ui.copied.as_deref() == Some(id.as_str()) {
                    this.chat_ui.copied = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The model picker (ChatModelPicker, reduced to the provider choice; models come from the provider settings).
    fn model_menu(&self, trigger: impl IntoElement, cx: &mut Context<Self>) -> gpui_kit::component::popover::Popover {
        let active = self.settings.active_provider().to_string();
        let mut entries = vec![crate::select::MenuEntry::Label("Modell für diesen Chat".into())];
        for p in ["claude", "codex", "local"] {
            if !self.settings.provider(p).enabled {
                continue;
            }
            let label = mindpalace_core::run_ai::provider_label(&self.settings, p);
            let detail = format!("{}{}", self.chat_model_name(p, None), if p == active { " · Standard" } else { "" });
            let current = self.chat_ui.provider.as_deref().unwrap_or(&active) == p;
            let icon = match p {
                "claude" => "sparkle",
                "codex" => "terminal",
                _ => "server",
            };
            let pick = p.to_string();
            entries.push(
                crate::select::MenuEntry::item(icon, label, move |ws, cx| {
                    ws.chat_ui.provider = Some(pick.clone());
                    if let Some(id) = ws.current_chat.clone()
                        && let Some(c) = ws.chats.chats.iter_mut().find(|c| c.id == id)
                    {
                        c.provider = Some(pick.clone());
                        ws.persist_chats(cx);
                    }
                    cx.notify();
                })
                .detail(detail)
                .checked(current),
            );
        }
        crate::select::menu("chat-model-menu", trigger, entries, rems(17.), cx)
    }
}

/* ---------------- Markdown rendering (ChatMarkdown.tsx) ---------------- */

impl Workspace {
    fn md_blocks(&self, blocks: &[Block], key: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        let mut out = vec![];
        for (i, b) in blocks.iter().enumerate() {
            let k = format!("{key}.{i}");
            let el = match b {
                Block::Heading(level, text) => div()
                    .when(i > 0, |d| d.pt(px(6.)))
                    .map(|d| match level {
                        1 => d.t_lg().semibold(),
                        2 => d.t_base().semibold(),
                        _ => d.t_sm().semibold(),
                    })
                    .child(self.md_inline(text, &k, cx))
                    .into_any_element(),
                Block::Para(text) => div().child(self.md_inline(text, &k, cx)).into_any_element(),
                Block::Code(text) => div()
                    .rounded_md()
                    .bg(t.muted)
                    .border_1()
                    .border_color(a(t.border, 0.6))
                    .px_3()
                    .py_2()
                    .t_xs()
                    .font_family("Consolas")
                    .children(text.lines().map(|l| div().min_h(px(16.)).child(l.to_string())))
                    .into_any_element(),
                Block::Quote(inner) => {
                    let children = self.md_blocks(inner, &k, cx);
                    div().border_l_2().border_color(t.border).pl_3().text_color(t.muted_foreground).flex().flex_col().gap_2().children(children).into_any_element()
                }
                Block::Rule => div().my_1().h_px().bg(t.border).into_any_element(),
                Block::List { ordered, start, items } => {
                    let mut rows = vec![];
                    for (j, it) in items.iter().enumerate() {
                        let marker = if let Some(done) = it.checked {
                            div().flex().w_5().flex_shrink_0().pt(px(4.)).child(checkbox(done, false, 0.75, cx)).into_any_element()
                        } else if *ordered {
                            div().w_5().flex_shrink_0().text_color(t.muted_foreground).child(format!("{}.", start + j as u32)).into_any_element()
                        } else {
                            div().w_5().flex_shrink_0().flex().justify_center().pt(px(9.)).child(div().size(px(4.)).rounded_full().bg(a(t.foreground, 0.5))).into_any_element()
                        };
                        let kk = format!("{k}.{j}");
                        let text = self.md_inline(&it.text, &kk, cx);
                        let children = self.md_blocks(&it.children, &kk, cx);
                        rows.push(div().flex().gap_1().child(marker).child(div().min_w_0().flex_1().flex().flex_col().gap_1().child(text).children(children)));
                    }
                    div().flex().flex_col().gap_1().children(rows).into_any_element()
                }
                Block::Table { head, rows } => div()
                    .rounded_md()
                    .border_1()
                    .border_color(t.border)
                    .overflow_hidden()
                    .t_xs()
                    .child(div().flex().bg(t.muted).medium().children(head.iter().map(|h| div().flex_1().min_w_0().px_2().py_1().child(h.clone()))))
                    .children(rows.iter().map(|r| div().flex().border_t_1().border_color(a(t.border, 0.6)).children(r.iter().map(|c| div().flex_1().min_w_0().px_2().py_1().child(c.clone())))))
                    .into_any_element(),
            };
            out.push(el);
        }
        out
    }

    /// Inline text: bold / italic / code as highlights; citations render as the entry's title (clickable, jumps to
    /// the entry), links open in the browser.
    fn md_inline(&self, text: &str, key: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let spans = chat::parse_inline(text);
        let mut s = String::new();
        let mut hl: Vec<(std::ops::Range<usize>, HighlightStyle)> = vec![];
        let mut clicks: Vec<(std::ops::Range<usize>, Result<String, String>)> = vec![];
        for sp in spans {
            if let Some(id) = &sp.cite {
                // the citation sits after the cited statement, separated by one space
                while s.ends_with(' ') {
                    s.pop();
                }
                if !s.is_empty() && !s.ends_with(['\n', '(']) {
                    s.push(' ');
                }
                let start = s.len();
                match self.data.entries.iter().find(|e| &e.id == id) {
                    Some(e) => {
                        s.push_str(if e.is_task() { "↳ " } else { "◇ " });
                        s.push_str(&e.title);
                        hl.push((
                            start..s.len(),
                            HighlightStyle {
                                font_weight: Some(FontWeight::MEDIUM),
                                color: Some(t.foreground),
                                underline: Some(UnderlineStyle { thickness: px(1.), color: Some(a(t.foreground, 0.22)), wavy: false }),
                                ..Default::default()
                            },
                        ));
                        clicks.push((start..s.len(), Ok(id.clone())));
                    }
                    None => {
                        s.push_str("gelöschter Eintrag");
                        hl.push((start..s.len(), HighlightStyle { color: Some(t.muted_foreground), strikethrough: Some(StrikethroughStyle { thickness: px(1.), color: None }), ..Default::default() }));
                    }
                }
                continue;
            }
            let start = s.len();
            s.push_str(&sp.text);
            let range = start..s.len();
            if range.is_empty() {
                continue;
            }
            let mut style = HighlightStyle::default();
            let mut styled = false;
            if sp.bold {
                style.font_weight = Some(FontWeight::SEMIBOLD);
                styled = true;
            }
            if sp.italic {
                style.font_style = Some(FontStyle::Italic);
                styled = true;
            }
            if sp.code {
                style.background_color = Some(a(t.foreground, if t.dark { 0.1 } else { 0.06 }));
                styled = true;
            }
            if let Some(href) = &sp.link {
                style.underline = Some(UnderlineStyle { thickness: px(1.), color: Some(a(t.foreground, 0.4)), wavy: false });
                styled = true;
                clicks.push((range.clone(), Err(href.clone())));
            }
            if styled {
                hl.push((range, style));
            }
        }
        let styled = StyledText::new(s).with_highlights(hl);
        if clicks.is_empty() {
            return div().child(styled).into_any_element();
        }
        let ws = cx.entity().downgrade();
        let ranges: Vec<_> = clicks.iter().map(|(r, _)| r.clone()).collect();
        let targets: Vec<_> = clicks.into_iter().map(|(_, t)| t).collect();
        InteractiveText::new(SharedString::from(format!("md-{key}")), styled)
            .on_click(ranges, move |ix, _window, cx| match &targets[ix] {
                Ok(id) => {
                    let id = id.clone();
                    ws.update(cx, |ws, cx| ws.jump_to_entry(&id, cx)).ok();
                }
                Err(href) => cx.open_url(href),
            })
            .into_any_element()
    }
}
