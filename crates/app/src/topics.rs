//! Topic actions (TopicMenu.tsx, Sidebar.tsx InlineInput / NewTopicButton) and the trash actions.

use crate::select::{MenuEntry, menu_keyed};
use crate::state::Selection;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::capture::{Draft, add_drafts};
use mindpalace_core::model::EntryKind;
use mindpalace_core::ops;

/// What the sidebar's inline field is doing.
#[derive(Clone, PartialEq)]
pub enum Inline {
    NewTopic { parent: Option<String> },
    NewTask { topic: String },
    Rename { topic: String },
}

impl Workspace {
    pub fn start_inline(&mut self, what: Inline, window: &mut Window, cx: &mut Context<Self>) {
        let value = match &what {
            Inline::Rename { topic } => self.data.topic(topic).map(|t| t.name.clone()).unwrap_or_default(),
            _ => String::new(),
        };
        if let Inline::NewTopic { parent: Some(p) } | Inline::NewTask { topic: p } = &what {
            self.ui.tree_open.insert(p.clone());
        }
        self.inline = Some(what.clone());
        self.inline_error = None;
        let placeholder = match &what {
            Inline::NewTask { .. } => tr!("Neue Aufgabe", "New task"),
            Inline::NewTopic { parent: Some(_) } => tr!("Name des Unterthemas", "Name of the subtopic"),
            _ => tr!("Name des Themas", "Name of the topic"),
        };
        self.inline_input.update(cx, |s, cx| {
            s.set_placeholder(placeholder, window, cx);
            s.set_value(value, window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    pub fn cancel_inline(&mut self, cx: &mut Context<Self>) {
        if self.inline.take().is_some() {
            self.inline_error = None;
            cx.notify();
        }
    }

    /// Enter in the inline field.
    pub fn submit_inline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let v = self.inline_input.read(cx).value().trim().to_string();
        let Some(what) = self.inline.clone() else { return };
        if v.is_empty() {
            self.inline_error = Some(tr!("Bitte einen Titel eingeben.", "Please enter a title.").into());
            cx.notify();
            return;
        }
        match what {
            Inline::NewTopic { parent } => {
                let mut new_id = String::new();
                let name = v.clone();
                let p = parent.clone();
                self.commit(trf!("Thema „{v}“ angelegt", "Added topic “{v}”"), |d| new_id = ops::create_topic(d, &name, p.as_deref()), cx);
                self.inline = None;
                self.select(Selection::Topic(new_id), cx);
            }
            Inline::NewTask { topic } => {
                let path = self.data.topic_path(&topic);
                let time = self.settings.default_reminder_time().to_string();
                let draft = Draft { kind: EntryKind::Aufgabe, title: v.clone(), topic_path: path, ..Default::default() };
                self.commit_toast(trf!("„{v}“ angelegt", "Added “{v}”"), move |d| { add_drafts(d, &[draft], "", &time); }, cx);
                // stays open for the next task (Sidebar.tsx keeps adding)
                self.inline_input.update(cx, |s, cx| s.set_value("", window, cx));
            }
            Inline::Rename { topic } => {
                let name = v.clone();
                self.commit(trf!("Thema in „{v}“ umbenannt", "Topic renamed to “{v}”"), |d| ops::rename_topic(d, &topic, &name), cx);
                self.inline = None;
            }
        }
        cx.notify();
    }

    /// The inline field as a sidebar row at `depth`.
    pub fn inline_row(&self, depth: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let indent = crate::sidebar::row_inset() + px(depth as f32 * crate::sidebar::LEVEL);
        let err = self.inline_error.clone();
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .py_1()
            .pl(indent - px(8.))
            .child(
                div()
                    .flex()
                    .h_8()
                    .items_center()
                    .rounded_md()
                    .border_1()
                    .border_color(if err.is_some() { a(t.destructive, 0.6) } else { t.ring })
                    .bg(t.background)
                    .px_2()
                    .child(gpui_kit::component::input::Input::new(&self.inline_input).appearance(false).px_0().t_sm()),
            )
            .when_some(err, |d, e| d.child(div().px_1().t_xs().text_color(t.destructive_foreground).child(e)))
            .into_any_element()
    }

    /// TopicMenu.tsx entries.
    pub fn topic_menu_entries(&self, id: &str) -> Vec<MenuEntry> {
        let current = self.data.topic(id).and_then(|t| t.default_assignee.clone());
        let has_open = ops::folder_has_open_tasks(&self.data, id);
        let mut v = vec![];
        let i = id.to_string();
        v.push(MenuEntry::item_win("pencil", tr!("Umbenennen", "Rename"), move |ws, window, cx| ws.start_inline(Inline::Rename { topic: i.clone() }, window, cx)));
        let i = id.to_string();
        v.push(MenuEntry::item_win("shapes", tr!("Symbol …", "Icon …"), move |ws, window, cx| ws.open_palette(crate::palette::Palette::IconPick(i.clone()), window, cx)));
        let i = id.to_string();
        v.push(MenuEntry::item_win("folder-plus", tr!("Unterthema anlegen", "Add subtopic"), move |ws, window, cx| ws.start_inline(Inline::NewTopic { parent: Some(i.clone()) }, window, cx)));
        let i = id.to_string();
        v.push(MenuEntry::item_win("square-check", tr!("Aufgabe anlegen", "Add task"), move |ws, window, cx| ws.start_inline(Inline::NewTask { topic: i.clone() }, window, cx)));
        v.push(MenuEntry::Separator);
        v.push(MenuEntry::Label(tr!("Liegt in", "Parent topic").into()));
        let parent = self.data.topic(id).and_then(|t| t.parent_id.clone());
        let i = id.to_string();
        v.push(MenuEntry::item("arrow-up-to-line", tr!("Oberste Ebene", "Top level"), move |ws, cx| ws.move_topic(&i, None, cx)).checked(parent.is_none()));
        let mut targets: Vec<(String, String)> = self
            .data
            .topics
            .iter()
            .filter(|t| !t.archived && t.id != id && !ops::is_ancestor(&self.data, id, &t.id))
            .map(|t| (t.id.clone(), self.data.topic_path(&t.id)))
            .collect();
        targets.sort_by_key(|(_, p)| mindpalace_core::markdown::de_key(p));
        for (tid, path) in targets {
            let i = id.to_string();
            let checked = parent.as_deref() == Some(tid.as_str());
            v.push(MenuEntry::item("folder", path, move |ws, cx| ws.move_topic(&i, Some(&tid), cx)).checked(checked));
        }
        v.push(MenuEntry::Separator);
        v.push(MenuEntry::Label(tr!("Standard-Bearbeiter", "Default assignee").into()));
        for code in &self.data.assignees {
            let i = id.to_string();
            let c = code.clone();
            v.push(MenuEntry::item("user-round", code.clone(), move |ws, cx| ws.set_default_assignee(&i, Some(&c), cx)).checked(current.as_deref() == Some(code.as_str())));
        }
        let i = id.to_string();
        v.push(MenuEntry::item("user-round-x", tr!("Keinen", "None"), move |ws, cx| ws.set_default_assignee(&i, None, cx)).checked(current.is_none()));
        v.push(MenuEntry::Separator);
        let i = id.to_string();
        v.push(MenuEntry::item("archive", if has_open { tr!("Gedanken & Erledigtes archivieren", "Archive thoughts & completed tasks") } else { tr!("Ordner archivieren", "Archive folder") }, move |ws, cx| ws.archive_topic(&i, cx)));
        let i = id.to_string();
        v.push(MenuEntry::item("trash", tr!("In den Papierkorb", "Move to trash"), move |ws, cx| ws.trash_topic(&i, cx)).destructive());
        v
    }

    pub fn topic_menu(&self, key: impl Into<ElementId>, id: &str, trigger: impl IntoElement, cx: &mut Context<Self>) -> gpui_kit::component::popover::Popover {
        menu_keyed(key, Some(format!("topic:{id}")), trigger, self.topic_menu_entries(id), rems(15.), cx)
    }

    pub fn move_topic(&mut self, id: &str, parent: Option<&str>, cx: &mut Context<Self>) {
        let mut probe = self.data.clone();
        match ops::move_topic(&mut probe, id, parent) {
            Err(e) if e.is_empty() => {}
            Err(e) => self.show_toast(e, crate::history::ToastKind::Plain, cx),
            Ok(()) => {
                let name = self.data.topic(id).map(|t| t.name.clone()).unwrap_or_default();
                let target = parent.map(|p| self.data.topic_path(p)).unwrap_or_else(|| tr!("oberste Ebene", "top level").into());
                let (id, parent) = (id.to_string(), parent.map(str::to_string));
                self.commit_toast(trf!("„{name}“ nach {target} verschoben", "Moved “{name}” to {target}"), move |d| { ops::move_topic(d, &id, parent.as_deref()).ok(); }, cx);
            }
        }
    }

    pub fn set_default_assignee(&mut self, id: &str, code: Option<&str>, cx: &mut Context<Self>) {
        let label = code.map(|c| trf!("Standard-Bearbeiter {c}", "Default assignee {c}")).unwrap_or_else(|| tr!("Standard-Bearbeiter entfernt", "Default assignee removed").into());
        let (id, code) = (id.to_string(), code.map(str::to_string));
        self.commit(label, move |d| ops::set_topic_default_assignee(d, &id, code.as_deref()), cx);
    }

    pub fn archive_topic(&mut self, id: &str, cx: &mut Context<Self>) {
        let name = self.data.topic(id).map(|t| t.name.clone()).unwrap_or_default();
        match ops::archive_plan(&self.data, id) {
            ops::ArchivePlan::Folder => {
                let id = id.to_string();
                self.commit_toast(trf!("Ordner „{name}“ archiviert", "Archived folder “{name}”"), move |d| ops::archive_topic(d, &id), cx);
            }
            ops::ArchivePlan::Entries(ids) => {
                let label = trf!("Gedanken & Erledigtes in „{name}“ archiviert ({})", "Archived thoughts & completed tasks in “{name}” ({})", ids.len());
                self.archive_entries_labeled(ids, label, cx);
            }
        }
    }

    pub fn unarchive_topic(&mut self, id: &str, cx: &mut Context<Self>) {
        let name = self.data.topic(id).map(|t| t.name.clone()).unwrap_or_default();
        let id = id.to_string();
        self.commit_toast(trf!("Ordner „{name}“ zurückgeholt", "Restored folder “{name}”"), move |d| ops::unarchive_topic(d, &id), cx);
    }

    pub fn trash_topic(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(t) = self.data.topic(id) else { return };
        let name = t.name.clone();
        let extra = self.data.topics.iter().filter(|x| x.parent_id.as_deref() == Some(id)).count() + self.data.entries.iter().filter(|e| e.topic_id.as_deref() == Some(id)).count();
        let label = if extra > 0 { trf!("„{name}“ in den Papierkorb (+{extra})", "Moved “{name}” to the trash (+{extra})") } else { trf!("„{name}“ in den Papierkorb", "Moved “{name}” to the trash") };
        if self.selection == Selection::Topic(id.to_string()) {
            self.select(Selection::All, cx);
        }
        let id = id.to_string();
        self.commit_toast(label, move |d| { ops::trash_topic(d, &id); }, cx);
    }

    pub fn restore_trash(&mut self, trash_id: &str, cx: &mut Context<Self>) {
        let id = trash_id.to_string();
        self.commit_toast(tr!("Aus dem Papierkorb wiederhergestellt", "Restored from the trash"), move |d| ops::restore_trash(d, &id), cx);
    }

    pub fn purge_trash(&mut self, trash_id: &str, cx: &mut Context<Self>) {
        let id = trash_id.to_string();
        self.commit_toast(tr!("Endgültig gelöscht", "Deleted permanently"), move |d| ops::purge_trash(d, &id), cx);
    }

    pub fn empty_trash(&mut self, cx: &mut Context<Self>) {
        let n = self.data.trash.len();
        self.commit_toast(trf!("Papierkorb geleert ({n})", "Trash emptied ({n})"), |d| d.trash.clear(), cx);
    }
}
