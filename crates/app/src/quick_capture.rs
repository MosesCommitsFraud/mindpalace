//! Quick capture ("Schnellerfassung", QuickCapture.tsx + lib/quickCapture.ts + electron/main.ts): the global
//! hotkey opens a small always-on-top composer. Enter saves the note at once (raw, like "Direkt speichern") in
//! the main window's data, then it is formulated in the background and the AI's first proposal is applied to
//! the saved entry (further proposals become extra entries). Escape or leaving the window closes it.

use crate::hotkey::Hotkey;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::capture::{self, Draft};
use mindpalace_core::model::EntryKind;
use mindpalace_core::{ai, providers::Task, time};
use std::time::Duration;

const WIDTH: f32 = 680.;
/// Card height with one line of text; each further line adds LINE (auto-grow up to 8 lines).
const HEIGHT: f32 = 112.;
const LINE: f32 = 24.;
const PICKER: f32 = 260.;

struct QuickGlobal {
    main: WeakEntity<Workspace>,
    quick: Option<AnyWindowHandle>,
}

impl Global for QuickGlobal {}

/// From `Workspace::new`: remembers the main view and polls the global hotkey (re-registered when the setting changes).
pub fn register_main(_window: &mut Window, cx: &mut Context<Workspace>) {
    cx.set_global(QuickGlobal { main: cx.entity().downgrade(), quick: None });
    let mut hotkey = Hotkey::new();
    let mut registered: Option<String> = None;
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_millis(120)).await;
            let Ok(accel) = this.update(cx, |ws, _| ws.settings.global_hotkey().to_string()) else { break };
            if registered.as_deref() != Some(accel.as_str()) {
                match hotkey.set(&accel) {
                    Ok(()) => eprintln!("[hotkey] registered {accel:?}"),
                    Err(e) => eprintln!("[hotkey] {e}"),
                }
                registered = Some(accel);
            }
            if hotkey.pressed() {
                eprintln!("[hotkey] pressed");
                cx.update(toggle);
            }
        }
    })
    .detach();
    // `mindpalace.exe --quick-capture` (Electron: second instance with that flag) opens it right away.
    if std::env::args().any(|a| a == "--quick-capture") {
        cx.defer(|cx| toggle(cx));
    }
}

/// electron/main.ts toggleQuickWindow: closes it when it is open and focused, otherwise opens / focuses it.
pub fn toggle(cx: &mut App) {
    let Some(g) = cx.try_global::<QuickGlobal>() else { return };
    if let Some(h) = g.quick {
        let active = cx.update_window(h, |_, w, _| w.is_window_active()).unwrap_or(false);
        let closed = cx
            .update_window(h, |_, w, _| {
                if active {
                    w.remove_window();
                } else {
                    w.activate_window();
                }
            })
            .is_err();
        if active || closed {
            cx.global_mut::<QuickGlobal>().quick = None;
        }
        if !closed {
            return;
        }
    }
    open(cx);
}

fn open(cx: &mut App) {
    let main = cx.global::<QuickGlobal>().main.clone();
    let Some(ws) = main.upgrade() else { return };
    let topics = {
        let d = &ws.read(cx).data;
        let mut v: Vec<(String, String)> = d.topics.iter().filter(|t| !t.archived).map(|t| (t.id.clone(), d.topic_path(&t.id))).collect();
        v.sort_by_key(|(_, p)| mindpalace_core::markdown::de_key(p));
        v
    };
    // centred on the display, a quarter from the top (positionQuickWindow)
    let display = cx.primary_display().map(|d| d.bounds()).unwrap_or(Bounds::new(point(px(0.), px(0.)), size(px(1600.), px(900.))));
    let origin = point(display.origin.x + (display.size.width - px(WIDTH)) / 2., display.origin.y + display.size.height * 0.24);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size(px(WIDTH), px(HEIGHT))))),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_decorations: Some(WindowDecorations::Client),
        ..Default::default()
    };
    let task = gpui_kit::open_window(opts, cx, move |window, cx| cx.new(|cx| QuickCapture::new(main, topics, window, cx)));
    cx.spawn(async move |cx| {
        match task.await {
            Err(e) => eprintln!("[quick] window failed: {e:#}"),
            Ok((h, _)) => cx.update(|cx| {
                if cx.has_global::<QuickGlobal>() {
                    cx.global_mut::<QuickGlobal>().quick = Some(h);
                }
            }),
        }
    })
    .detach();
}

pub struct QuickCapture {
    main: WeakEntity<Workspace>,
    input: Entity<TextareaState>,
    topics: Vec<(String, String)>,
    topic: Option<String>,
    picking: bool,
    lines: usize,
    _subs: Vec<Subscription>,
}

impl QuickCapture {
    fn new(main: WeakEntity<Workspace>, topics: Vec<(String, String)>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 8).placeholder(tr!("Gedanke oder Aufgabe …", "Thought or task …")));
        input.update(cx, |s, cx| s.focus(window, cx));
        let enter = cx.subscribe_in(&input, window, |this, input, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { shift: false, .. } => this.submit(window, cx),
            InputEvent::Change => {
                let lines = input.read(cx).value().lines().count().clamp(1, 8);
                if lines != this.lines {
                    this.lines = lines;
                    this.fit(window);
                }
                cx.notify();
            }
            _ => {}
        });
        // losing focus hides it (QuickCapture.tsx onBlur)
        let blur = cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                close(window, cx);
            }
        });
        Self { main, input, topics, topic: None, picking: false, lines: 1, _subs: vec![enter, blur] }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.input.read(cx).value().trim().to_string();
        if note.is_empty() {
            self.input.update(cx, |s, cx| s.set_value("", window, cx));
            return;
        }
        let topic = self.topic.clone();
        self.main.update(cx, |ws, cx| ws.quick_capture(note, topic, cx)).ok();
        close(window, cx);
    }

    fn set_picking(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.picking = on;
        self.fit(window);
        cx.notify();
    }

    /// The window is exactly the card: grows with the text and the topic list.
    fn fit(&self, window: &mut Window) {
        let h = HEIGHT + (self.lines - 1) as f32 * LINE + if self.picking { PICKER } else { 0. };
        window.resize(size(px(WIDTH), px(h)));
    }
}

fn close(window: &mut Window, cx: &mut App) {
    if let Some(g) = cx.try_global::<QuickGlobal>()
        && g.quick == Some(window.window_handle())
    {
        cx.global_mut::<QuickGlobal>().quick = None;
    }
    window.remove_window();
}

impl Render for QuickCapture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.tokens().clone();
        let label = self.topic.as_deref().and_then(|id| self.topics.iter().find(|(i, _)| i == id)).map(|(_, p)| p.clone()).unwrap_or_else(|| tr!("Thema: automatisch", "Topic: automatic").into());
        let empty = self.input.read(cx).value().trim().is_empty();
        let hover = t.accent;
        let kbd = |k: &str| div().px_1().rounded_sm().border_1().border_color(t.border).bg(t.muted).text_size(px(11.)).child(k.to_string());
        let _ = window;
        div()
            .size_full()
            .bg(t.popover)
            .font_family("Funnel Sans")
            .text_color(t.foreground)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    if this.picking {
                        this.set_picking(false, window, cx);
                    } else {
                        close(window, cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .overflow_hidden()
                    .border_1()
                    .border_color(modal_border(&t))
                    .bg(t.popover)
                    .child(div().px_4().pt_3p5().pb_1().child(Textarea::new(&self.input).appearance(false).with_size(gpui_kit::component::Size::Size(px(15.)))))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_2()
                            .pt_1()
                            .pb_2()
                            .child(
                                div()
                                    .id("qc-topic")
                                    .flex()
                                    .h_7()
                                    .max_w(rems(16.))
                                    .items_center()
                                    .gap_1p5()
                                    .px_2()
                                    .rounded_control()
                                    .cursor_pointer()
                                    .t_xs()
                                    .text_color(t.muted_foreground)
                                    .hover(move |s| s.bg(hover))
                                    .child(lucide("folder").size_3p5().flex_shrink_0())
                                    .child(div().truncate().child(label))
                                    .child(lucide("chevron-down").size_3p5().opacity(0.7))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let on = !this.picking;
                                        this.set_picking(on, window, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .ml_2()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .t_xs()
                                    .text_color(a(t.muted_foreground, 0.8))
                                    .child(kbd("Enter"))
                                    .child(tr!("speichern", "save"))
                                    .child(lucide("folder-search").size_3())
                                    .child(div().ml_1p5().child(kbd("Esc")))
                                    .child(tr!("schließen", "close")),
                            )
                            .child(
                                div()
                                    .id("qc-send")
                                    .ml_auto()
                                    .flex()
                                    .size_8()
                                    .flex_shrink_0()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .cursor_pointer()
                                    .bg(if empty { a(t.foreground, 0.12) } else { t.primary })
                                    .text_color(if empty { t.muted_foreground } else { t.primary_foreground })
                                    .child(lucide("arrow-up").size_4())
                                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                            ),
                    )
                    .when(self.picking, |d| {
                        let rows = std::iter::once((String::new(), tr!("Thema: automatisch", "Topic: automatic").to_string())).chain(self.topics.iter().cloned());
                        d.child(
                            div().id("qc-topics").h(px(PICKER - 16.)).overflow_y_scroll().border_t_1().border_color(a(t.border, 0.5)).p_1().children(rows.enumerate().map(|(i, (id, path))| {
                                let on = self.topic.as_deref().unwrap_or("") == id;
                                div()
                                    .id(("qc-t", i))
                                    .flex()
                                    .h_8()
                                    .items_center()
                                    .gap_2()
                                    .px_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .t_sm()
                                    .when(on, |d| d.bg(t.secondary))
                                    .hover(move |s| s.bg(hover))
                                    .child(lucide(if id.is_empty() { "folder-search" } else { "folder" }).size_4().text_color(t.muted_foreground))
                                    .child(div().truncate().child(path))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.topic = (!id.is_empty()).then(|| id.clone());
                                        this.set_picking(false, window, cx);
                                        this.input.update(cx, |s, cx| s.focus(window, cx));
                                    }))
                            })),
                        )
                    }),
            )
    }
}

/// Assignee.tsx parseAssigneeTag: the first "@CODE" sets the assignee and is removed from the text.
fn parse_tag(text: &str) -> (String, Option<String>) {
    let mut code = None;
    let words: Vec<&str> = text
        .split(' ')
        .filter(|w| {
            if code.is_none()
                && let Some(c) = w.strip_prefix('@')
            {
                let c = c.trim_matches(|ch: char| !ch.is_alphanumeric()).to_uppercase();
                if !c.is_empty() && c.chars().count() <= 8 {
                    code = Some(c);
                    return false;
                }
            }
            true
        })
        .collect();
    (words.join(" ").trim().to_string(), code)
}

impl Workspace {
    /// lib/quickCapture.ts handleQuickCapture.
    pub fn quick_capture(&mut self, note: String, topic: Option<String>, cx: &mut Context<Self>) {
        let topic = topic.filter(|id| self.data.topics.iter().any(|t| &t.id == id));
        // raw entry like "Direkt speichern": an @-tag makes it a task, otherwise a thought
        let (clean, assignee) = parse_tag(&note);
        let mut lines = clean.lines();
        let first = lines.next().unwrap_or("").trim().to_string();
        let long = first.chars().count() > 90;
        let kind = if assignee.is_some() { EntryKind::Aufgabe } else { EntryKind::Gedanke };
        let draft = Draft {
            kind,
            title: if long { format!("{} …", first.chars().take(87).collect::<String>()) } else { first },
            body: if lines.next().is_some() || long { clean.clone() } else { String::new() },
            topic_path: topic.as_deref().map(|id| self.data.topic_path(id)).unwrap_or_default(),
            urgent: kind == EntryKind::Aufgabe && capture::looks_urgent(&note),
            assignee: assignee.unwrap_or_default(),
            ..Default::default()
        };
        if draft.title.trim().is_empty() {
            return;
        }
        let reminder_time = self.settings.default_reminder_time().to_string();
        let mut id = String::new();
        let raw_note = note.clone();
        self.commit_toast(tr!("Schnellerfassung gespeichert", "Quick capture saved"), |d| id = capture::add_drafts(d, &[draft], &raw_note, &reminder_time).pop().unwrap_or_default(), cx);
        if id.is_empty() {
            return;
        }
        let saved_at = self.data.entries.iter().find(|e| e.id == id).map(|e| e.updated_at).unwrap_or(0);
        let prompt = ai::build_formulate_prompt(&note, &self.data, topic.as_deref());
        let settings = self.settings.clone();
        cx.spawn(async move |this, cx| {
            let res = cx.background_spawn(async move { mindpalace_core::run_ai::run_ai(&settings, Task::Formulate, &prompt, &ai::formulate_schema()) }).await;
            this.update(cx, |this, cx| this.apply_quick_proposals(&id, saved_at, &note, topic, res, cx)).ok();
        })
        .detach();
    }

    fn apply_quick_proposals(&mut self, id: &str, saved_at: i64, note: &str, topic: Option<String>, res: Result<mindpalace_core::run_ai::AiResult, String>, cx: &mut Context<Self>) {
        let parsed = res.and_then(|ok| serde_json::from_value::<ai::Formulated>(ok.data).map_err(|e| trf!("Antwort unlesbar: {e}", "Couldn't read the AI's answer: {e}")));
        let formulated = match parsed {
            Ok(f) => f,
            Err(e) => {
                self.show_toast(trf!("Schnellerfassung gespeichert, Ausformulieren fehlgeschlagen: {e}", "Quick capture saved, but writing it up failed: {e}"), crate::history::ToastKind::Plain, cx);
                return;
            }
        };
        let resolved = capture::resolve_formulated(formulated.entries, &self.data);
        let mut drafts = capture::to_drafts(resolved, note, &self.data, None, topic.as_deref(), topic.as_deref());
        drafts.retain(|d| !d.title.trim().is_empty());
        drafts.truncate(8);
        if drafts.is_empty() {
            return;
        }
        // edited, moved or deleted in the meantime: the user's version wins
        match self.data.entries.iter().find(|e| e.id == id) {
            Some(e) if e.updated_at == saved_at && !e.archived => {}
            _ => return,
        }
        let first = drafts.remove(0);
        let (id, note, time_s) = (id.to_string(), note.to_string(), self.settings.default_reminder_time().to_string());
        self.commit_toast(
            trf!("„{}“ ausformuliert", "Wrote up “{}”", first.title.trim()),
            move |d| {
                let topic_id = if !first.topic_path.trim().is_empty() {
                    capture::find_topic_by_path(d, &first.topic_path).map(|t| t.id.clone()).or_else(|| capture::ensure_topic_path(d, &first.topic_path))
                } else {
                    d.entries.iter().find(|e| e.id == id).and_then(|e| e.topic_id.clone())
                };
                let task = first.kind == EntryKind::Aufgabe;
                let assignee = if task { (!first.assignee.is_empty()).then(|| first.assignee.clone()).or_else(|| capture::inherited_assignee(d, topic_id.as_deref())) } else { None };
                if let Some(a) = &assignee
                    && !d.assignees.contains(a)
                {
                    d.assignees.push(a.clone());
                }
                let now = time::now_ms();
                let Some(e) = d.entries.iter_mut().find(|e| e.id == id) else { return };
                e.kind = first.kind;
                e.title = first.title.trim().to_string();
                e.body = first.body.trim().to_string();
                e.bullets = if task { vec![] } else { first.bullets.iter().filter(|b| !b.trim().is_empty()).cloned().collect() };
                e.topic_id = topic_id;
                e.due = (task && !first.due.is_empty()).then(|| first.due.clone());
                let urgent = task && (first.urgent || capture::looks_urgent(&note));
                e.priority = if urgent { 4 } else { 0 };
                e.urgent = urgent;
                e.subtasks = if task { first.subtasks.iter().filter(|s| !s.trim().is_empty()).map(|s| mindpalace_core::model::Subtask { id: mindpalace_core::model::uid(), text: s.trim().to_string(), done: false }).collect() } else { vec![] };
                e.assignee = assignee;
                e.recurrence = if task { first.recurrence.clone() } else { None };
                if task && e.remind_at.is_none() {
                    e.remind_at = mindpalace_core::reminders::default_remind_at(e.due.as_deref(), &time_s, now);
                }
                e.updated_at = now;
                if !drafts.is_empty() {
                    capture::add_drafts(d, &drafts, &note, &time_s);
                }
            },
            cx,
        );
    }
}
