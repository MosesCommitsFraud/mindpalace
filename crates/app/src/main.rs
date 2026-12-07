//! Mindpalace (GPUI) – prototype: title bar, topic sidebar, entry list from the real data folder,
//! and a composer that formulates a note through Claude Code. Read-only: nothing is saved yet.

use gpui_kit::component::{
    ActiveTheme, Icon, Sizable, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{InputEvent, Textarea, TextareaState},
    scroll::ScrollableElement as _,
    sidebar::{Sidebar, SidebarGroup, SidebarHeader, SidebarMenu, SidebarMenuItem},
    tag::Tag,
    v_flex,
};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::{
    ai::{self, Formulated},
    model::{Entry, MindpalaceData},
    providers::{self, Task},
    settings::Settings,
    storage,
};
use std::time::Instant;

#[derive(Clone, PartialEq)]
enum Selection {
    All,
    Topic(String),
}

enum Formulating {
    Idle,
    Running,
    Done { result: Formulated, model: Option<String>, secs: f32 },
    Failed(String),
}

struct MainView {
    settings: Settings,
    data: MindpalaceData,
    load_error: Option<String>,
    selection: Selection,
    composer: Entity<TextareaState>,
    formulating: Formulating,
    _subs: Vec<Subscription>,
}

impl MainView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load();
        let (data, load_error) = match settings.data_dir() {
            None => (MindpalaceData::default(), Some("Es ist noch kein Datenordner gewählt.".to_string())),
            Some(dir) => match storage::load(&dir) {
                Ok(d) => (d.unwrap_or_default(), None),
                Err(e) => (MindpalaceData::default(), Some(format!("{e:#}"))),
            },
        };
        let composer = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 8).placeholder("Notiz eingeben … (Enter: ausformulieren)"));
        composer.update(cx, |s, cx| s.focus(window, cx));
        let sub = cx.subscribe_in(&composer, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = ev {
                this.formulate(window, cx);
            }
        });
        Self { settings, data, load_error, selection: Selection::All, composer, formulating: Formulating::Idle, _subs: vec![sub] }
    }

    fn selected_topic(&self) -> Option<&str> {
        match &self.selection {
            Selection::All => None,
            Selection::Topic(id) => Some(id),
        }
    }

    fn formulate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.composer.read(cx).value().trim().to_string();
        if note.is_empty() || matches!(self.formulating, Formulating::Running) {
            return;
        }
        // Enter inserted a newline before the event; the note itself is what was typed.
        self.composer.update(cx, |s, cx| s.set_value(note.clone(), window, cx));
        let prompt = ai::build_formulate_prompt(&note, &self.data, self.selected_topic());
        let settings = self.settings.clone();
        self.formulating = Formulating::Running;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let res = cx
                .background_spawn(async move { providers::run_claude(&settings, Task::Formulate, &prompt, &ai::formulate_schema()) })
                .await;
            let secs = started.elapsed().as_secs_f32();
            this.update(cx, |this, cx| {
                this.formulating = match res {
                    Ok(ok) => match serde_json::from_value::<Formulated>(ok.data) {
                        Ok(result) => Formulating::Done { result, model: ok.model, secs },
                        Err(e) => Formulating::Failed(format!("Antwort unlesbar: {e}")),
                    },
                    Err(e) => Formulating::Failed(e),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn topic_items(&self, parent: Option<&str>, cx: &mut Context<Self>) -> Vec<SidebarMenuItem> {
        self.data
            .child_topics(parent)
            .into_iter()
            .map(|t| {
                let id = t.id.clone();
                let open = self.data.open_task_count(Some(&t.id));
                let children = self.topic_items(Some(&t.id), cx);
                let mut item = SidebarMenuItem::new(t.name.clone())
                    .id(SharedString::from(format!("topic-{}", t.id)))
                    .icon(IconName::Folder)
                    .active(self.selection == Selection::Topic(t.id.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selection = Selection::Topic(id.clone());
                        cx.notify();
                    }));
                if open > 0 {
                    item = item.suffix(move |_, cx| div().text_xs().text_color(cx.theme().muted_foreground).child(open.to_string()));
                }
                if !children.is_empty() {
                    item = item.default_open(true).children(children);
                }
                item
            })
            .collect()
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let all_open = self.data.open_task_count(None);
        Sidebar::new("sidebar")
            .w(px(260.))
            .header(SidebarHeader::new().child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child("mindpalace")))
            .child(
                SidebarGroup::new("Übersicht").child(
                    SidebarMenu::new().child(
                        SidebarMenuItem::new("Alle Einträge")
                            .icon(IconName::Inbox)
                            .active(self.selection == Selection::All)
                            .suffix(move |_, cx| div().text_xs().text_color(cx.theme().muted_foreground).child(all_open.to_string()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.selection = Selection::All;
                                cx.notify();
                            })),
                    ),
                ),
            )
            .child(SidebarGroup::new("Themen").child(SidebarMenu::new().children(self.topic_items(None, cx))))
    }

    fn entry_row(&self, e: &Entry, ix: usize, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let icon = if !e.is_task() {
            IconName::Lightbulb
        } else if e.done {
            IconName::CircleCheck
        } else {
            IconName::Circle
        };
        let path = e.topic_id.as_deref().map(|t| self.data.topic_path(t)).unwrap_or_default();
        h_flex()
            .id(("entry", ix))
            .gap_3()
            .px_3()
            .py_2()
            .rounded(theme.radius)
            .hover(|s| s.bg(theme.accent))
            .child(Icon::new(icon).small().text_color(if e.priority >= 4 { theme.danger } else { theme.muted_foreground }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().when(e.done, |d| d.line_through().text_color(theme.muted_foreground)).child(e.title.clone()))
                    .when(!e.body.is_empty(), |d| d.child(div().text_sm().truncate().text_color(theme.muted_foreground).child(e.body.clone()))),
            )
            .when(!e.subtasks.is_empty(), |d| {
                d.child(div().text_xs().text_color(theme.muted_foreground).child(format!("{}/{}", e.subtasks_done(), e.subtasks.len())))
            })
            .when_some(e.due.clone(), |d, due| d.child(div().text_xs().text_color(theme.muted_foreground).child(due)))
            .when_some(e.assignee.clone(), |d, a| d.child(Tag::secondary().small().child(a)))
            .when(matches!(self.selection, Selection::All) && !path.is_empty(), |d| {
                d.child(div().text_xs().text_color(theme.muted_foreground).max_w(px(180.)).truncate().child(path))
            })
    }

    fn formulate_panel(&self, cx: &App) -> Option<AnyElement> {
        let theme = cx.theme();
        let body: AnyElement = match &self.formulating {
            Formulating::Idle => return None,
            Formulating::Running => div().text_sm().text_color(theme.muted_foreground).child("Claude formuliert …").into_any_element(),
            Formulating::Failed(e) => div().text_sm().text_color(theme.danger).child(e.clone()).into_any_element(),
            Formulating::Done { result, model, secs } => v_flex()
                .gap_2()
                .child(div().text_xs().text_color(theme.muted_foreground).child(format!(
                    "{} Eintrag/Einträge · {} · {secs:.1} s (Vorschau, wird noch nicht gespeichert)",
                    result.entries.len(),
                    model.clone().unwrap_or_else(|| "Claude".into())
                )))
                .children(result.entries.iter().map(|f| {
                    v_flex()
                        .gap_1()
                        .p_3()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .gap_2()
                                .child(Icon::new(if f.kind == "aufgabe" { IconName::Circle } else { IconName::Lightbulb }).small())
                                .child(div().font_weight(FontWeight::MEDIUM).child(f.title.clone()))
                                .when(f.urgent, |d| d.child(Tag::danger().small().child("dringend")))
                                .when(!f.assignee.is_empty(), |d| d.child(Tag::secondary().small().child(f.assignee.clone())))
                                .when(!f.due.is_empty(), |d| d.child(div().text_xs().child(f.due.clone()))),
                        )
                        .when(!f.body.is_empty(), |d| d.child(div().text_sm().child(f.body.clone())))
                        .children(f.bullets.iter().map(|b| div().text_sm().child(format!("• {b}"))))
                        .children(f.subtasks.iter().map(|s| div().text_sm().child(format!("☐ {s}"))))
                        .when(!f.topic_path.is_empty(), |d| d.child(div().text_xs().text_color(theme.muted_foreground).child(f.topic_path.clone())))
                }))
                .into_any_element(),
        };
        Some(div().p_3().rounded(theme.radius).bg(theme.muted).child(body).into_any_element())
    }
}

impl Render for MainView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let topic = self.selected_topic().map(str::to_owned);
        let title = topic.as_deref().map(|t| self.data.topic_path(t)).unwrap_or_else(|| "Alle Einträge".into());
        let entries: Vec<Entry> = self.data.entries_in(topic.as_deref()).into_iter().cloned().collect();
        let running = matches!(self.formulating, Formulating::Running);
        let panel = self.formulate_panel(cx);
        let rows: Vec<AnyElement> = entries.iter().enumerate().map(|(i, e)| self.entry_row(e, i, cx).into_any_element()).collect();

        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(TitleBar::new().child(div().text_sm().text_color(cx.theme().muted_foreground).child("Mindpalace")))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .gap_4()
                            .p_6()
                            .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).child(title))
                            .when_some(self.load_error.clone(), |d, e| d.child(div().text_color(cx.theme().danger).child(e)))
                            .child(
                                v_flex()
                                    .gap_2()
                                    .child(Textarea::new(&self.composer))
                                    .child(
                                        h_flex().justify_end().child(
                                            Button::new("formulate")
                                                .primary()
                                                .small()
                                                .icon(IconName::Sparkles)
                                                .label("Ausformulieren")
                                                .loading(running)
                                                .on_click(cx.listener(|this, _, window, cx| this.formulate(window, cx))),
                                        ),
                                    ),
                            )
                            .when_some(panel, |d, p| d.child(p))
                            .child(
                                div()
                                    .id("entries")
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scrollbar()
                                    .child(v_flex().gap_1().children(rows)),
                            ),
                    ),
            )
    }
}

fn main() {
    let started = Instant::now();
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1200.), px(800.)), cx)),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(opts, cx, move |window, cx| {
            let view = cx.new(|cx| MainView::new(window, cx));
            eprintln!("[startup] window ready after {} ms", started.elapsed().as_millis());
            view
        })
        .detach_and_log_err(cx);
    });
}
