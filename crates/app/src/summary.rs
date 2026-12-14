//! "Mit … zusammenfassen" (MainView.tsx summarize): who does what by when, stored on the topic or the view.

use crate::state::{Derived, Selection};
use crate::workspace::Workspace;
use gpui_kit::*;
use mindpalace_core::model::TopicSummary;
use mindpalace_core::{ai, providers::Task, time};

impl Workspace {
    /// The summary key of the current view: a topic id, "all" or "unsorted".
    pub fn summary_key(&self) -> Option<String> {
        if !self.search.trim().is_empty() {
            return None;
        }
        match &self.selection {
            Selection::Topic(id) => Some(id.clone()),
            Selection::All => Some("all".into()),
            Selection::Unsorted => Some("unsorted".into()),
            _ => None,
        }
    }

    pub fn summarize(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.summary_key() else { return };
        if self.summarizing.is_some() {
            return;
        }
        let prompt = if key == "all" || key == "unsorted" {
            let d = Derived::new(&self.data);
            let base: Vec<_> = self.base_entries(&d).into_iter().filter(|e| !e.archived).collect();
            ai::build_entries_summary_prompt(&self.data, if key == "all" { "alle Einträge" } else { "die unsortierten Einträge" }, &base)
        } else {
            ai::build_summary_prompt(&self.data, &key)
        };
        let settings = self.settings.clone();
        self.summarizing = Some(key.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx.background_spawn(async move { mindpalace_core::run_ai::run_ai(&settings, Task::Summarize, &prompt, &ai::summary_schema()) }).await;
            this.update(cx, |this, cx| {
                this.summarizing = None;
                match res {
                    Ok(ok) => {
                        let text = ai::summary_text(&ok.data);
                        let k = key.clone();
                        this.commit(tr!("Zusammenfassung erstellt", "Summary created"), move |d| {
                            let s = TopicSummary { text, at: time::now_ms() };
                            if k == "all" || k == "unsorted" {
                                d.view_summaries.insert(k, s);
                            } else if let Some(t) = d.topics.iter_mut().find(|t| t.id == k) {
                                t.summary = Some(s);
                            }
                        }, cx);
                        this.ui.group_open.insert(format!("sum:{key}"));
                    }
                    Err(e) => this.show_toast(trf!("Zusammenfassung fehlgeschlagen: {e}", "Summary failed: {e}"), crate::history::ToastKind::Plain, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn remove_summary(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.summary_key() else { return };
        self.commit_toast(tr!("Zusammenfassung entfernt", "Summary removed"), move |d| {
            if key == "all" || key == "unsorted" {
                d.view_summaries.remove(&key);
            } else if let Some(t) = d.topics.iter_mut().find(|t| t.id == key) {
                t.summary = None;
            }
        }, cx);
    }
}
