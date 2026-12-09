//! Changes to the data (port of src/renderer/lib/actions.ts), saved shortly after each change.

use crate::workspace::Workspace;
use gpui_kit::*;
use mindpalace_core::model::{MindpalaceData, Subtask, uid};
use mindpalace_core::{reminders, storage, time};
use std::time::Duration;

impl Workspace {
    /// Applies a change as one undoable step (store.ts commit) and schedules a save.
    pub fn commit(&mut self, label: impl Into<String>, f: impl FnOnce(&mut MindpalaceData), cx: &mut Context<Self>) {
        self.commit_opts(label, false, f, cx)
    }

    /// Like `commit`, and shows a toast with "Rückgängig".
    pub fn commit_toast(&mut self, label: impl Into<String>, f: impl FnOnce(&mut MindpalaceData), cx: &mut Context<Self>) {
        self.commit_opts(label, true, f, cx)
    }

    fn commit_opts(&mut self, label: impl Into<String>, toast: bool, f: impl FnOnce(&mut MindpalaceData), cx: &mut Context<Self>) {
        let label = label.into();
        let prev = self.data.clone();
        f(&mut self.data);
        self.push_undo(label.clone(), prev);
        if toast {
            self.show_toast(label, crate::history::ToastKind::Undo, cx);
        }
        self.schedule_save(cx);
    }

    /// Debounced save (the Electron store's scheduleSave).
    pub fn schedule_save(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.save_scheduled {
            return;
        }
        self.save_scheduled = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let Ok(Some((dir, data, mirror))) = this.update(cx, |this, _| {
                this.save_scheduled = false;
                this.settings.data_dir().map(|d| (d, this.data.clone(), this.settings.markdown_mirror()))
            }) else {
                return;
            };
            let res = cx.background_spawn(async move { storage::save_all(&dir, &data, mirror) }).await;
            this.update(cx, |this, cx| {
                this.save_error = res.err().map(|e| format!("{e:#}"));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// actions.ts toggleDone: a recurring task checked off creates its next occurrence.
    pub fn toggle_done(&mut self, id: &str, cx: &mut Context<Self>) {
        crate::ui::note_toggle(&format!("done:{id}"));
        let Some(e) = self.data.entries.iter().find(|e| e.id == id) else { return };
        let repeat = !e.done && e.is_task() && e.recurrence.is_some();
        let label = if e.done {
            format!("„{}“ wieder geöffnet", e.title)
        } else if repeat {
            format!("„{}“ erledigt, nächste Wiederholung angelegt", e.title)
        } else {
            format!("„{}“ erledigt", e.title)
        };
        let id = id.to_string();
        let default_time = self.settings.default_reminder_time().to_string();
        self.commit_opts(
            label,
            repeat,
            move |d| {
                let now = time::now_ms();
                let Some(x) = d.entries.iter_mut().find(|e| e.id == id) else { return };
                let repeat = (!x.done && x.is_task())
                    .then(|| x.recurrence.clone())
                    .flatten()
                    .map(|r| reminders::next_occurrence(x.due.as_deref(), &r.kind, r.interval, &time::local_date_stamp()));
                x.done = !x.done;
                x.done_at = x.done.then_some(now);
                x.updated_at = now;
                if let Some(next_due) = repeat {
                    let mut n = x.clone();
                    n.id = uid();
                    n.done = false;
                    n.done_at = None;
                    n.remind_at = reminders::shift_reminder(x.remind_at, x.due.as_deref(), &next_due, &default_time, now);
                    n.due = Some(next_due);
                    n.subtasks = x.subtasks.iter().map(|s| Subtask { id: uid(), text: s.text.clone(), done: false }).collect();
                    n.pinned = false;
                    n.created_at = now;
                    n.updated_at = now;
                    // the rule moves on to the new occurrence
                    x.recurrence = None;
                    d.entries.push(n);
                }
            },
            cx,
        );
    }

    pub fn toggle_subtask(&mut self, entry_id: &str, sub_id: &str, cx: &mut Context<Self>) {
        crate::ui::note_toggle(&format!("sub:{sub_id}"));
        let (entry_id, sub_id) = (entry_id.to_string(), sub_id.to_string());
        self.commit(
            "Unteraufgabe abgehakt",
            move |d| {
                if let Some(e) = d.entries.iter_mut().find(|e| e.id == entry_id)
                    && let Some(s) = e.subtasks.iter_mut().find(|s| s.id == sub_id)
                {
                    s.done = !s.done;
                    e.updated_at = time::now_ms();
                }
            },
            cx,
        );
    }
}

impl Workspace {
    /// actions.ts trashEntry: the entry moves into data.trash (kept 30 days).
    pub fn trash_entry(&mut self, id: &str, cx: &mut Context<Self>) {
        let title = self.data.entries.iter().find(|e| e.id == id).map(|e| e.title.clone()).unwrap_or_default();
        let id = id.to_string();
        self.commit_toast(
            format!("„{title}“ in den Papierkorb"),
            move |d| {
                if let Some(i) = d.entries.iter().position(|e| e.id == id) {
                    let removed = d.entries.remove(i);
                    d.trash.push(serde_json::json!({ "id": uid(), "deletedAt": time::now_ms(), "type": "entry", "entry": removed }));
                }
            },
            cx,
        );
    }

    pub fn archive_entries(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let label = if ids.len() == 1 { "Eintrag archiviert".to_string() } else { format!("{} Einträge archiviert", ids.len()) };
        self.archive_entries_labeled(ids, label, cx);
    }

    pub fn archive_entries_labeled(&mut self, ids: Vec<String>, label: String, cx: &mut Context<Self>) {
        self.commit_toast(
            label,
            move |d| {
                let now = time::now_ms();
                for e in d.entries.iter_mut().filter(|e| ids.contains(&e.id)) {
                    e.archived = true;
                    e.archived_at = Some(now);
                    e.pinned = false;
                }
            },
            cx,
        );
    }

    pub fn set_pinned(&mut self, id: &str, pinned: bool, cx: &mut Context<Self>) {
        let id = id.to_string();
        self.commit(
            if pinned { "Angeheftet" } else { "Nicht mehr angeheftet" },
            move |d| {
                if let Some(e) = d.entries.iter_mut().find(|e| e.id == id) {
                    e.pinned = pinned;
                    e.updated_at = time::now_ms();
                }
            },
            cx,
        );
    }

    pub fn set_priority(&mut self, id: &str, p: u8, cx: &mut Context<Self>) {
        const LABEL: [&str; 5] = ["Keine Priorität", "Niedrig", "Mittel", "Hoch", "Dringend"];
        let label = if p == 0 { "Priorität entfernt".to_string() } else { format!("Priorität: {}", LABEL[p.min(4) as usize]) };
        let id = id.to_string();
        self.commit(
            label,
            move |d| {
                if let Some(e) = d.entries.iter_mut().find(|e| e.id == id) {
                    e.priority = p;
                    e.urgent = p == 4;
                    e.updated_at = time::now_ms();
                }
            },
            cx,
        );
    }
}
