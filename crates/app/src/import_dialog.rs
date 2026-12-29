//! Imports (ImportDialog.tsx, lib/importer.ts, Capture.tsx importMessage):
//! - backups (Mindpalace or the old Gedankenbuch artifact, ZIP or JSON): preview dialog, merged as one undo step;
//! - messages (Outlook .msg, .eml, text files, clipboard incl. Teams / Outlook copies, links): dropped on the
//!   window, picked or pasted (Ctrl+Shift+V), then formulated like a note and shown as proposals.

use crate::state::Selection;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::{Formulating, Workspace};
use gpui_kit::*;
use mindpalace_core::ai::{self, Formulated};
use mindpalace_core::capture::{Draft, resolve_formulated, to_drafts};
use mindpalace_core::import::{self, Backup, BackupSource, ImportedMessage};
use mindpalace_core::model::{Entry, EntryKind};
use mindpalace_core::providers::Task;
use std::time::Instant;

/// The backup waiting for confirmation in the import dialog.
pub struct ImportState {
    pub backup: Backup,
}

impl Workspace {
    /* ---------------- backups ---------------- */

    /// "Sicherung oder Gedankenbuch importieren …": pick a .zip / .json and show what was recognised.
    pub fn import_backup(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(tr!("Sicherung importieren", "Import backup").into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let parsed = cx.background_spawn(async move { std::fs::read(&path).map_err(|e| trf!("Die Datei konnte nicht gelesen werden: {e}", "Couldn't read the file: {e}")).and_then(|b| import::parse_backup(&b)) }).await;
            this.update(cx, |this, cx| {
                match parsed {
                    Ok(backup) => this.import = Some(ImportState { backup }),
                    Err(e) => this.show_toast(e, crate::history::ToastKind::Plain, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn apply_import(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.import.take() else { return };
        let label = import::backup_label(&state.backup);
        let inc = state.backup.data;
        self.commit_toast(label, move |d| import::merge_backup(d, &inc), cx);
    }

    pub fn render_import_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.import.as_ref()?;
        let t = cx.tokens().clone();
        let data = &p.backup.data;
        let active: Vec<&Entry> = data.entries.iter().filter(|e| !e.archived).collect();
        let thoughts: Vec<&&Entry> = active.iter().filter(|e| e.kind == EntryKind::Gedanke).collect();
        let tasks: Vec<&&Entry> = active.iter().filter(|e| e.kind == EntryKind::Aufgabe).collect();
        let open = tasks.iter().filter(|e| !e.done).count();
        let urgent = tasks.iter().filter(|e| !e.done && e.urgent).count();
        let archived = data.entries.iter().filter(|e| e.archived).count();
        let unsorted = active.iter().filter(|e| e.topic_id.is_none()).count();
        let sub_topics = data.topics.iter().filter(|t| t.parent_id.is_some()).count();
        let arch_topics = data.topics.iter().filter(|t| t.archived).count();
        let cur_t: std::collections::HashSet<&str> = self.data.topics.iter().map(|t| t.id.as_str()).collect();
        let cur_e: std::collections::HashSet<&str> = self.data.entries.iter().map(|e| e.id.as_str()).collect();
        let updates = data.topics.iter().filter(|t| cur_t.contains(t.id.as_str())).count() + data.entries.iter().filter(|e| cur_e.contains(e.id.as_str())).count();
        let new_people: Vec<&String> = data.assignees.iter().filter(|a| !self.data.assignees.contains(a)).collect();
        let mut people: Vec<String> = vec![];
        for a in data.entries.iter().flat_map(|e| e.who()) {
            if !people.contains(a) {
                people.push(a.clone());
            }
        }
        let join = |parts: Vec<String>| parts.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        let nz = |n: usize, s: &str| if n > 0 { format!("{n} {s}") } else { String::new() };
        let gb = p.backup.source == BackupSource::Gedankenbuch;
        let stat = |icon: &'static str, label: &'static str, value: usize, detail: String| {
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .py_2p5()
                .border_b_1()
                .border_color(a(t.border, 0.5))
                .child(lucide(icon).size_4().flex_shrink_0().text_color(t.muted_foreground))
                .child(div().t_sm().child(label))
                .child(div().min_w_0().flex_1().truncate().text_right().mono().t_px(12., 16.).text_color(t.faint).child(detail))
                .child(div().w_10().flex_shrink_0().text_right().mono().t_sm().child(value.to_string()))
        };
        let note = |text: String| div().flex().gap_2().child(lucide("circle-check").size_3p5().flex_shrink_0().mt(px(1.))).child(div().min_w_0().flex_1().child(text));
        let mut notes = vec![];
        if unsorted > 0 {
            notes.push(trf!("{unsorted} Einträge ohne Thema landen unter „Unsortiert“.", "{unsorted} entries without a topic will go to “Unsorted”."));
        }
        if !new_people.is_empty() {
            notes.push(trf!("Neue Kürzel werden angelegt: {}.", "New assignees will be created: {}.", new_people.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
        }
        notes.push(if updates > 0 {
            trf!("{updates} Themen oder Einträge gibt es schon; sie werden mit dem Stand aus der Datei überschrieben.", "{updates} topics or entries already exist and will be replaced by the version in the file.")
        } else {
            tr!("Nichts davon gibt es schon. Vorhandene Daten bleiben unverändert.", "Everything in it is new. Your existing data stays untouched.").into()
        });
        notes.push(tr!("Rückgängig ist danach mit Strg+Z möglich.", "You can undo this with Ctrl+Z afterwards.").into());
        let total = data.topics.len() + data.entries.len();
        let with_bullets = thoughts.iter().filter(|e| !e.bullets.is_empty()).count();
        let pinned = thoughts.iter().filter(|e| e.pinned).count();
        let card = div()
            .id("import-dialog")
            .occlude()
            .flex()
            .flex_col()
            .gap_4()
            .w(rems(32.))
            .max_w(relative(0.92))
            .rounded(px(12.))
            .border_1()
            .border_color(modal_border(&t))
            .bg(t.popover)
            .p_5()
            .shadow(modal_shadow(&t))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().t_base().semibold().child(if gb { tr!("Aus dem Gedankenbuch übernehmen", "Import from Gedankenbuch") } else { tr!("Sicherung importieren", "Import backup") }))
                    .child(div().t_sm().text_color(t.muted_foreground).child(if gb {
                        tr!("Die Datei stammt aus dem alten Gedankenbuch-Artifact. Das wurde darin erkannt:", "This file comes from the old Gedankenbuch artifact. Here is what it contains:")
                    } else {
                        tr!("Das wurde in der Mindpalace-Sicherung erkannt:", "Here is what this Mindpalace backup contains:")
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(a(t.border, 0.7))
                    .bg(t.card)
                    .child(stat("folder", tr!("Themen", "Topics"), data.topics.len(), join(vec![nz(sub_topics, tr!("Unterthemen", "subtopics")), nz(arch_topics, tr!("archiviert", "archived"))])))
                    .child(stat("lightbulb", tr!("Gedanken", "Thoughts"), thoughts.len(), join(vec![nz(with_bullets, tr!("mit Stichpunkten", "with bullet points")), nz(pinned, tr!("angeheftet", "pinned"))])))
                    .child(stat("list-todo", tr!("Aufgaben", "Tasks"), tasks.len(), join(vec![trf!("{open} offen", "{open} open"), nz(tasks.len() - open, tr!("erledigt", "done")), nz(urgent, tr!("dringend", "urgent"))])))
                    .child(stat("archive", tr!("Archiv", "Archive"), archived, String::new()))
                    .child(stat("users", tr!("Bearbeiter", "Assignees"), people.len(), people.iter().take(8).cloned().collect::<Vec<_>>().join(", ")).border_b_0()),
            )
            .child(div().flex().flex_col().gap_1p5().t_xs().text_color(t.muted_foreground).children(notes.into_iter().map(note)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("imp-cancel", BtnVariant::Ghost, BtnSize::Sm, cx).child(tr!("Abbrechen", "Cancel")).on_click(cx.listener(|ws, _, _, cx| {
                        ws.import = None;
                        cx.notify();
                    })))
                    .child(
                        button("imp-apply", BtnVariant::Primary, BtnSize::Sm, cx)
                            .child(lucide("file-braces").size_4())
                            .child(trf!("{total} übernehmen", "Import {total}"))
                            .on_click(cx.listener(|ws, _, _, cx| ws.apply_import(cx))),
                    ),
            );
        Some(
            div()
                .id("import-dim")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., if t.dark { 0.45 } else { 0.18 }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|ws, _, _, cx| {
                        ws.import = None;
                        cx.notify();
                    }),
                )
                .child(pop_in(card, "import-pop", 32., 0.92))
                .into_any_element(),
        )
    }

    /// MINDPALACE_DEBUG_IMPORT=<file>: a .zip / .json opens the backup dialog, anything else is imported as a
    /// message (for screenshots and tests without the file picker).
    pub fn apply_debug_import(&mut self, cx: &mut Context<Self>) {
        let Ok(path) = std::env::var("MINDPALACE_DEBUG_IMPORT") else { return };
        let path = std::path::PathBuf::from(path);
        let lower = path.to_string_lossy().to_lowercase();
        if lower.ends_with(".zip") || lower.ends_with(".json") {
            match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| import::parse_backup(&b)) {
                Ok(backup) => self.import = Some(ImportState { backup }),
                Err(e) => eprintln!("[import] {e}"),
            }
        } else {
            self.import_files(vec![path], cx);
        }
    }

    /* ---------------- messages ---------------- */

    /// importer.ts importFromClipboard (Ctrl+Shift+V).
    pub fn import_from_clipboard(&mut self, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
        if let Some(link) = mindpalace_core::share::clipboard_link(&text) {
            self.receive_link(link, cx);
            return;
        }
        match import::parse_text_import(&text, None) {
            Some(m) => self.import_message(m, cx),
            None => self.show_toast(tr!("Die Zwischenablage ist leer.", "The clipboard is empty."), crate::history::ToastKind::Plain, cx),
        }
    }

    /// Files dropped on the window or picked: the first importable one is read (importFromDrop).
    pub fn import_files(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        let name_of = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let usable: Vec<std::path::PathBuf> = paths.iter().filter(|p| import::is_importable_file(&name_of(p))).cloned().collect();
        let Some(first) = usable.first().cloned() else {
            if let Some(p) = paths.first() {
                self.show_toast(trf!("„{}“ kann nicht importiert werden – nur .msg, .eml, Text oder Links.", "“{}” cannot be imported, only .msg, .eml, text or links.", name_of(p)), crate::history::ToastKind::Plain, cx);
            }
            return;
        };
        let name = name_of(&first);
        let more = usable.len() > 1;
        cx.spawn(async move |this, cx| {
            let n = name.clone();
            let res = cx.background_spawn(async move { std::fs::read(&first).map_err(|e| (e.to_string(), None)).and_then(|b| import::parse_import_file(&n, &b).map_err(|(e, f)| (e, Some(f)))) }).await;
            this.update(cx, |this, cx| {
                match res {
                    Ok(m) => this.import_message(m, cx),
                    Err((e, fallback)) => {
                        this.show_toast(trf!("„{name}“ konnte nicht gelesen werden: {e}", "Couldn't read “{name}”: {e}"), crate::history::ToastKind::Plain, cx);
                        if let Some(f) = fallback {
                            this.import_message(f, cx);
                        }
                    }
                }
                if more {
                    this.show_toast(trf!("Nur „{name}“ übernommen – bitte Dateien einzeln ablegen.", "Only “{name}” was imported. Please drop one file at a time."), crate::history::ToastKind::Plain, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// "Datei importieren …" (.msg, .eml, .txt, .html).
    pub fn pick_import_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(tr!("Nachricht importieren", "Import message").into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            this.update(cx, |this, cx| this.import_files(paths, cx)).ok();
        })
        .detach();
    }

    /// Capture.tsx importMessage: mail / Teams message / text → proposals for review (AI when it answers,
    /// else one plain task draft). The source line becomes entry.original.
    pub fn import_message(&mut self, msg: ImportedMessage, cx: &mut Context<Self>) {
        if matches!(self.formulating, Formulating::Running) {
            self.show_toast(tr!("Es läuft gerade schon eine Ausformulierung.", "Another note is still being written up."), crate::history::ToastKind::Plain, cx);
            return;
        }
        // the composer (and its proposals) is hidden in trash / archive / people
        if matches!(self.selection, Selection::Trash | Selection::Archive(_) | Selection::People) || self.chat_open {
            self.select(Selection::All, cx);
        }
        let line = import::source_line(&msg);
        let context_topic = self.topic_choice.clone().or_else(|| self.selected_topic().map(str::to_owned));
        let topic_path = context_topic.as_deref().map(|t| self.data.topic_path(t)).unwrap_or_default();
        let plain = {
            let first = msg.body.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
            let title: String = [msg.subject.as_str(), first, msg.file_name.as_deref().unwrap_or("")]
                .into_iter()
                .find(|s| !s.is_empty())
                .unwrap_or(tr!("Importierte Nachricht", "Imported message"))
                .chars()
                .take(90)
                .collect();
            vec![Draft { kind: EntryKind::Aufgabe, title, body: msg.body.chars().take(600).collect(), topic_path, ..Default::default() }]
        };
        self.import_source = Some(msg.source.key().to_string());
        if msg.body.trim().is_empty() && msg.subject.is_empty() {
            self.formulating = Formulating::Done { drafts: plain, forms: vec![], active: 0, note: line, provider: String::new(), model: None, secs: 0. };
            cx.notify();
            return;
        }
        self.show_toast(trf!("Werte aus: {line}", "Analyzing: {line}"), crate::history::ToastKind::Plain, cx);
        let prompt = import::build_import_prompt(&msg, &self.data, context_topic.as_deref());
        let settings = self.settings.clone();
        let body = msg.body.clone();
        self.formulating = Formulating::Running;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let res = cx.background_spawn(async move { mindpalace_core::run_ai::run_ai(&settings, Task::Formulate, &prompt, &ai::formulate_schema()) }).await;
            let secs = started.elapsed().as_secs_f32();
            this.update(cx, |this, cx| {
                let (drafts, provider, model) = match res.map_err(|e| e.to_string()).and_then(|ok| {
                    serde_json::from_value::<Formulated>(ok.data).map(|f| (f, ok.provider, ok.model)).map_err(|e| trf!("Antwort unlesbar: {e}", "Couldn't read the AI's answer: {e}"))
                }) {
                    Ok((f, provider, model)) => {
                        let resolved = resolve_formulated(f.entries, &this.data);
                        let list = to_drafts(resolved, &body, &this.data, None, None, context_topic.as_deref());
                        (if list.is_empty() { plain } else { list }, provider, model)
                    }
                    Err(e) => {
                        this.show_toast(trf!("Import ausformulieren fehlgeschlagen: {e}", "Couldn't write up the import: {e}"), crate::history::ToastKind::Plain, cx);
                        (plain, String::new(), None)
                    }
                };
                this.formulating = Formulating::Done { drafts, forms: vec![], active: 0, note: line.clone(), provider, model, secs };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
