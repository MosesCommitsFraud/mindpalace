//! Everything the user can do to entries, topics, people and the trash.

use crate::keep::{Chosen, Note};
use crate::palace::{Palace, PalaceError};
use crate::view::{self, Capture, EntryView, Pair};
use mindpalace_palace::capture::{self, Draft};
use mindpalace_palace::model::{Entry, MindpalaceData, Subtask, uid};
use mindpalace_palace::resources::{Content, Resource};
use mindpalace_palace::time::{Captured, now_ms};
use mindpalace_palace::{backup, hints, icons, ops, people, reminders, share};
use serde_json::Value;

fn find<'a>(d: &'a mut MindpalaceData, id: &str) -> Option<&'a mut Entry> {
    d.entries.iter_mut().find(|e| e.id == id)
}

/// Changes one entry and notes the time.
fn edit(d: &mut MindpalaceData, id: &str, f: impl FnOnce(&mut Entry)) {
    if let Some(e) = find(d, id) {
        f(e);
        e.updated_at = now_ms();
    }
}

/// Hangs a link or a file on an entry or a topic.
pub(crate) fn attach(d: &mut MindpalaceData, owner: &str, r: Resource) {
    if let Some(t) = d.topics.iter_mut().find(|t| t.id == owner) {
        t.resources.push(r);
    } else {
        edit(d, owner, |e| e.resources.push(r));
    }
}

fn clean(list: &[String]) -> Vec<String> {
    list.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// Moves what differs between `before` and `after` into the entry. Fields the user did not touch are left alone:
/// another device may have changed them while the editor was open.
fn apply(d: &mut MindpalaceData, before: &EntryView, after: &EntryView) {
    if before.topic_id != after.topic_id {
        ops::move_entry(d, &after.id, after.topic_id.as_deref());
    }
    for c in &after.assignees {
        if !d.assignees.contains(c) {
            d.assignees.push(c.clone());
        }
    }
    edit(d, &after.id, |e| {
        if before.is_task != after.is_task {
            e.kind = view::kind(after.is_task);
            // turning a thought into a task keeps its points as steps, and back
            if after.is_task && e.subtasks.is_empty() {
                e.subtasks = std::mem::take(&mut e.bullets).into_iter().map(|text| Subtask { id: uid(), text, done: false }).collect();
            } else if !after.is_task && e.bullets.is_empty() {
                e.bullets = std::mem::take(&mut e.subtasks).into_iter().map(|s| s.text).collect();
                e.done = false;
                e.done_at = None;
            }
        }
        if before.title != after.title {
            e.title = after.title.clone();
        }
        if before.body != after.body {
            e.body = after.body.clone();
        }
        if before.bullets != after.bullets {
            e.bullets = after.bullets.clone();
        }
        if before.due != after.due {
            if let Some(new) = &after.due
                && before.remind_at == after.remind_at
            {
                e.remind_at = reminders::shift_reminder(e.remind_at, e.due.as_deref(), new, "09:00", now_ms());
            }
            e.due = after.due.clone();
        }
        if before.priority != after.priority {
            e.priority = after.priority.min(4);
            e.urgent = e.priority == 4;
        }
        if before.subtasks != after.subtasks && before.is_task == after.is_task {
            let edited = after.subtasks.iter().map(|s| Subtask { id: s.id.clone(), text: s.text.clone(), done: s.done }).collect();
            let known: Vec<String> = before.subtasks.iter().map(|s| s.id.clone()).collect();
            ops::set_subtasks(e, edited, &known);
        }
        if before.assignees != after.assignees {
            e.set_who(after.assignees.clone());
        }
        if before.pinned != after.pinned {
            e.pinned = after.pinned;
        }
        if before.repeat != after.repeat {
            e.recurrence = after.repeat.as_ref().map(view::recurrence);
        }
        if before.remind_at != after.remind_at {
            e.remind_at = after.remind_at;
        }
    });
}

/// Removes the topics that hold nothing and that nobody has touched since the AI made them up.
fn drop_unused(d: &mut MindpalaceData, topics: &[String]) {
    // a subtopic comes after the topic it lies in
    for id in topics.iter().rev() {
        let used = d.entries.iter().any(|e| e.topic_id.as_ref() == Some(id)) || d.topics.iter().any(|t| t.parent_id.as_ref() == Some(id));
        if !used {
            d.topics.retain(|t| &t.id != id || t.icon.is_some() || t.summary.is_some() || !t.resources.is_empty());
        }
    }
}

/// Fills in what only the capture form knows and a draft does not carry.
fn finish(d: &mut MindpalaceData, id: &str, c: &Chosen) {
    if let Some(at) = c.remind_at
        && let Some(e) = find(d, id)
    {
        e.remind_at = Some(at);
    }
    if let Some(p) = c.priority
        && let Some(e) = find(d, id)
    {
        e.priority = p.min(4);
        e.urgent = p == 4;
    }
}

#[uniffi::export]
impl Palace {
    /// Stores a note at once. With `use_ai` the AI works on it afterwards; whatever was set by hand stays. Returns
    /// the id of the entry, None when there was nothing to store. When a file cannot be
    /// taken over, nothing is stored.
    pub fn capture(&self, c: Capture) -> Result<Option<String>, PalaceError> {
        let captured = Captured::now();
        let chosen = Chosen {
            kind: c.is_task.map(view::kind),
            topic: c.topic_id.clone(),
            priority: c.priority.filter(|p| *p > 0),
            due: c.due.clone().filter(|d| !d.is_empty()),
            recurrence: c.repeat.as_ref().map(view::recurrence),
            remind_at: c.remind_at,
            assignees: c.assignees.clone(),
            subtasks: clean(&c.subtasks),
        };
        let text = [c.title.trim(), c.body.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        let (time, mut draft) = {
            let i = self.lock();
            let Some(draft) = capture::raw_draft(&i.data, &text, c.topic_id.as_deref()) else { return Ok(None) };
            (i.reminder_time(), draft)
        };
        let files = c.files.iter().map(|f| self.take_in(f)).collect::<Result<Vec<_>, _>>()?;
        // The first line is the title and the rest the description. A first line too long for a title stays in the
        // description as a whole.
        let first = text.lines().next().unwrap_or("");
        if first.chars().count() <= 90 {
            draft.body = draft.body.split_once('\n').map_or(String::new(), |x| x.1.trim().to_string());
        }
        if let Some(k) = chosen.wanted_kind() {
            draft.kind = k;
        }
        chosen.over(&mut draft);
        let id = self.commit(tr!("Erfasst", "Captured"), None, |d| {
            let id = capture::add_drafts(d, &[draft], &text, &time).pop()?;
            // the topic by its id: two topics may have the same path
            if let Some(e) = find(d, &id)
                && c.topic_id.is_some()
            {
                e.topic_id = c.topic_id.clone();
            }
            finish(d, &id, &chosen);
            files.into_iter().for_each(|f| attach(d, &id, f));
            Some(id)
        });
        let Some(id) = id else { return Ok(None) };
        if c.use_ai && self.ai_ready() {
            {
                let mut i = self.lock();
                let saved_at = i.data.entries.iter().find(|e| e.id == id).map_or(0, |e| e.updated_at);
                i.phone.notes.push(Note { entry: id.clone(), text, chosen, captured_ms: captured.ms(), utc_offset: captured.utc_offset_minutes(), saved_at, error: None });
            }
            self.after_change();
            self.work_on_notes();
        }
        Ok(Some(id))
    }

    /// Stores what changed between two states of the editor.
    pub fn update_entry(&self, before: EntryView, after: EntryView) {
        if before == after || before.id != after.id {
            return;
        }
        // edited by hand: a note still waiting stays as it is now. A proposal may be edited until it is settled.
        self.lock().phone.notes.retain(|n| n.entry != after.id);
        let group = format!("edit {}", after.id);
        self.commit(tr!("Änderung", "Edit"), Some(group), |d| apply(d, &before, &after));
    }

    /// Returns true when the task is done now.
    pub fn toggle_done(&self, id: String) -> bool {
        let time = self.lock().reminder_time();
        let done = self.lock().data.entries.iter().find(|e| e.id == id).is_some_and(|e| e.done);
        let label = if done { tr!("Wieder offen", "Open again") } else { tr!("Erledigt", "Done") };
        self.commit(label, None, |d| ops::toggle_done(d, &id, &time));
        !done
    }

    pub fn toggle_subtask(&self, id: String, subtask: String) {
        self.commit(tr!("Unteraufgabe", "Subtask"), None, |d| ops::toggle_subtask(d, &id, &subtask));
    }

    pub fn set_pinned(&self, id: String, pinned: bool) {
        self.commit(if pinned { tr!("Angepinnt", "Pinned") } else { tr!("Losgelöst", "Unpinned") }, None, |d| edit(d, &id, |e| e.pinned = pinned));
    }

    pub fn set_archived(&self, id: String, archived: bool) {
        self.commit(if archived { tr!("Archiviert", "Archived") } else { tr!("Zurückgeholt", "Brought back") }, None, |d| {
            let topic = d.entries.iter().find(|e| e.id == id).and_then(|e| e.topic_id.clone());
            if !archived {
                ops::unarchive_path(d, topic.as_deref());
            }
            edit(d, &id, |e| {
                e.archived = archived;
                e.archived_at = archived.then(now_ms);
            });
        });
    }

    pub fn move_entry(&self, id: String, topic: Option<String>) {
        self.commit(tr!("Verschoben", "Moved"), None, |d| ops::move_entry(d, &id, topic.as_deref()));
    }

    pub fn delete_entry(&self, id: String) {
        self.commit(tr!("In den Papierkorb gelegt", "Moved to the trash"), None, |d| ops::trash_entry(d, &id));
        self.lock().phone.notes.retain(|n| n.entry != id);
    }

    pub fn connect_entries(&self, a: String, b: String) {
        self.commit(tr!("Verknüpft", "Linked"), None, |d| ops::link_entries(d, &a, &b));
    }

    pub fn disconnect_entries(&self, a: String, b: String) {
        self.commit(tr!("Verknüpfung entfernt", "Link removed"), None, |d| ops::unlink_entries(d, &a, &b));
    }

    /// Adds a web address to an entry or a topic.
    pub fn add_web_link(&self, owner: String, address: String, name: String) -> Result<(), PalaceError> {
        let a = address.trim();
        let a = if a.contains("://") { a.to_string() } else { format!("https://{a}") };
        let host = a.strip_prefix("https://").or_else(|| a.strip_prefix("http://")).map(|r| r.split(['/', '?', '#']).next().unwrap_or(""));
        let Some(host) = host.filter(|h| h.contains('.') && !h.contains(char::is_whitespace)) else {
            return Err(PalaceError::new(tr!("Das ist keine Webadresse.", "This is not a web address.")));
        };
        let r = Resource { id: uid(), name: if name.trim().is_empty() { host.to_string() } else { name.trim().into() }, content: Content::Web(a) };
        self.commit(tr!("Link hinzugefügt", "Link added"), None, |d| attach(d, &owner, r));
        Ok(())
    }

    pub fn remove_resource(&self, owner: String, resource: String) {
        self.commit(tr!("Ressource entfernt", "Resource removed"), None, |d| {
            if let Some(t) = d.topics.iter_mut().find(|t| t.id == owner) {
                t.resources.retain(|r| r.id != resource);
            } else {
                edit(d, &owner, |e| e.resources.retain(|r| r.id != resource));
            }
        });
    }

    /// Settles a text two devices had changed: takes over the kept version, or drops it.
    pub fn settle_version(&self, id: String, version: String, take: bool) {
        self.commit(if take { tr!("Fassung übernommen", "Version restored") } else { tr!("Fassung verworfen", "Version dropped") }, None, |d| {
            edit(d, &id, |e| {
                let Some(Value::Array(list)) = e.extra.get_mut("versions") else { return };
                let Some(at) = list.iter().position(|v| v.get("id").and_then(Value::as_str) == Some(&version)) else { return };
                let v = list.remove(at);
                if list.is_empty() {
                    e.extra.shift_remove("versions");
                }
                if take {
                    match (v.get("field").and_then(Value::as_str), v.get("value")) {
                        (Some("title"), Some(Value::String(s))) => e.title = s.clone(),
                        (Some("body"), Some(Value::String(s))) => e.body = s.clone(),
                        (Some("bullets"), Some(Value::Array(a))) => e.bullets = a.iter().filter_map(Value::as_str).map(String::from).collect(),
                        _ => {}
                    }
                }
            });
        });
    }

    // Topics

    /// Returns the id of the new topic.
    pub fn add_topic(&self, name: String, icon: Option<String>, parent: Option<String>) -> String {
        self.commit(tr!("Thema angelegt", "Topic created"), None, |d| {
            let id = ops::create_topic(d, name.trim(), parent.as_deref());
            ops::set_topic_icon(d, &id, icon.as_deref());
            id
        })
    }

    pub fn update_topic(&self, id: String, name: String, icon: Option<String>, parent: Option<String>, default_assignee: Option<String>) -> Result<(), PalaceError> {
        self.commit(tr!("Thema geändert", "Topic changed"), None, |d| {
            let Some(old) = d.topic(&id).cloned() else { return Ok(()) };
            if old.parent_id != parent {
                ops::move_topic(d, &id, parent.as_deref()).map_err(PalaceError::new)?;
            }
            if old.name != name.trim() && !name.trim().is_empty() {
                ops::rename_topic(d, &id, name.trim());
            }
            if old.icon != icon {
                ops::set_topic_icon(d, &id, icon.as_deref());
            }
            if old.default_assignee != default_assignee {
                ops::set_topic_default_assignee(d, &id, default_assignee.as_deref());
            }
            Ok(())
        })
    }

    /// The topic goes to the trash; its subtopics and entries move one level up.
    pub fn delete_topic(&self, id: String) {
        self.commit(tr!("Thema in den Papierkorb gelegt", "Topic moved to the trash"), None, |d| ops::trash_topic(d, &id));
    }

    pub fn set_topic_archived(&self, id: String, archived: bool) {
        self.commit(if archived { tr!("Thema archiviert", "Topic archived") } else { tr!("Thema zurückgeholt", "Topic brought back") }, None, |d| {
            if archived { ops::archive_topic(d, &id) } else { ops::unarchive_topic(d, &id) }
        });
    }

    /// Topics with the same name in the same place, as they appear after pairing.
    pub fn same_topics(&self) -> Vec<Pair> {
        ops::same_topics(&self.lock().data).into_iter().map(|(a, b)| Pair { a, b }).collect()
    }

    pub fn merge_topics(&self, keep: String, from: String) {
        self.commit(tr!("Themen zusammengelegt", "Topics merged"), None, |d| ops::merge_topics(d, &keep, &from));
    }

    /// Names of matching icons, in German or English; everything for an empty query.
    pub fn find_icons(&self, query: String) -> Vec<String> {
        if query.trim().is_empty() { icons::icon_names().to_vec() } else { icons::search_icons(&query).into_iter().map(String::from).collect() }
    }

    // People

    /// Adds a person or changes one; `old_code` when the code itself changes.
    pub fn save_person(&self, old_code: Option<String>, code: String, name: String, aliases: String, me: bool) -> Result<(), PalaceError> {
        let code = people::clean_code(&code).map_err(PalaceError::new)?;
        if old_code.as_ref() != Some(&code) && self.lock().data.assignees.contains(&code) {
            return Err(PalaceError::new(trf!("Das Kürzel {code} gibt es schon.", "The code {code} already exists.")));
        }
        self.commit(tr!("Person gespeichert", "Person saved"), None, |d| {
            match &old_code {
                Some(old) if *old != code => people::rename_assignee(d, old, &code).map_err(PalaceError::new)?,
                Some(_) => {}
                None => people::add_assignee(d, &code),
            }
            people::set_assignee_info(d, &code, &name, &aliases);
            if me {
                d.me = Some(code.clone());
            } else if d.me.as_ref() == Some(&code) {
                d.me = None;
            }
            Ok(())
        })
    }

    pub fn delete_person(&self, code: String) {
        self.commit(tr!("Person entfernt", "Person removed"), None, |d| {
            people::remove_assignee(d, &code, true);
        });
    }

    // Trash

    pub fn restore(&self, trash_id: String) {
        self.commit(tr!("Wiederhergestellt", "Restored"), None, |d| ops::restore_trash(d, &trash_id));
    }

    pub fn purge(&self, trash_id: String) {
        self.commit(tr!("Endgültig gelöscht", "Deleted for good"), None, |d| ops::purge_trash(d, &trash_id));
        self.forget_steps();
    }

    pub fn empty_trash(&self) {
        self.commit(tr!("Papierkorb geleert", "Trash emptied"), None, |d| d.trash.clear());
        self.forget_steps();
    }

    // Duplicates

    pub fn duplicates(&self) -> Vec<Pair> {
        let i = self.lock();
        let open: Vec<&Entry> = mindpalace_palace::lists::live(&i.data).into_iter().filter(|e| !e.done).collect();
        hints::find_duplicate_pairs(&open, &i.data, 20).into_iter().map(|p| Pair { a: p.a, b: p.b }).collect()
    }

    pub fn ignore_duplicate(&self, a: String, b: String) {
        self.commit(tr!("Keine Dublette", "Not a duplicate"), None, |d| hints::ignore_duplicates(d, &[hints::pair_key(&a, &b)]));
    }

    // Files and links

    /// The same ZIP as on the PC: mindpalace.json and readable Markdown files.
    pub fn export(&self) -> Result<Exported, PalaceError> {
        let (mut data, device) = {
            let i = self.lock();
            (i.data.clone(), i.device_name())
        };
        let left_out = crate::files::put_in(&self.dir, &mut data, &device);
        let (name, bytes) = backup::backup_zip(&data).map_err(|e| PalaceError::new(e.to_string()))?;
        Ok(Exported { name, bytes, left_out })
    }

    /// Adds a backup of the PC or this app. Entries with the same id are replaced. Returns what was added.
    pub fn import(&self, bytes: Vec<u8>) -> Result<String, PalaceError> {
        let mut inc = backup::read_backup(&bytes).map_err(PalaceError::new)?;
        mindpalace_sync::normalize(&mut inc);
        crate::files::keep_known(&mut inc, &self.lock().data);
        let new = crate::files::take_out(&self.dir, &mut inc);
        self.lock().files_here.extend(new);
        self.keep_copy("before-import");
        self.commit(tr!("Import", "Import"), None, |d| backup::merge_backup(d, &inc));
        Ok(trf!("{} Einträge und {} Themen importiert", "{} entries and {} topics imported", inc.entries.len(), inc.topics.len()))
    }

    /// A link that contains the entry itself; None when it is too long for one.
    pub fn share_link(&self, id: String) -> Option<String> {
        share::encode(self.lock().data.entries.iter().find(|e| e.id == id)?)
    }

    /// Adds the entry in a `mindpalace://` link. Returns its id.
    pub fn open_link(&self, link: String) -> Option<String> {
        let draft: Draft = share::decode(share::clipboard_link(&link)?)?;
        let time = self.lock().reminder_time();
        self.commit(tr!("Eintrag hinzugefügt", "Entry added"), None, |d| capture::add_drafts(d, &[draft], "", &time).pop())
    }

    // Proposals

    /// The AI's version stays, or everything goes back to the note as it was typed.
    pub fn settle_proposal(&self, id: String, accept: bool) {
        let p = {
            let mut i = self.lock();
            let Some(at) = i.phone.proposals.iter().position(|p| p.entry == id) else { return };
            i.phone.proposals.remove(at)
        };
        if accept {
            self.commit(tr!("Vorschlag übernommen", "Draft accepted"), None, |d| drop_unused(d, &p.new_topics));
            self.after_change();
            return;
        }
        self.commit(tr!("Notiz behalten", "Note kept"), None, |d| {
            d.entries.retain(|e| !p.added.contains(&e.id));
            if let Some(e) = find(d, &id) {
                // links and files may have come in since
                let (links, resources) = (std::mem::take(&mut e.links), std::mem::take(&mut e.resources));
                *e = Entry { links, resources, updated_at: now_ms(), ..p.before };
            }
            drop_unused(d, &p.new_topics);
        });
    }

    /// Leaves a waiting note as it is, without AI.
    pub fn skip_ai(&self, id: String) {
        self.lock().phone.notes.retain(|n| n.entry != id);
        self.after_change();
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Exported {
    pub name: String,
    pub bytes: Vec<u8>,
    /// Files too large for a backup, or not on this phone.
    pub left_out: u32,
}

impl Palace {
    /// What is deleted for good must not linger in the undo steps.
    fn forget_steps(&self) {
        self.lock().undo.clear();
        self.observer.changed();
    }

    /// Sets a copy of the palace aside before something large happens to it.
    pub(crate) fn keep_copy(&self, why: &str) {
        self.flush();
        let dir = self.dir.join(mindpalace_palace::storage::BACKUP_DIR);
        let from = mindpalace_palace::storage::data_file(&self.dir);
        if std::fs::create_dir_all(&dir).is_ok() {
            std::fs::copy(from, dir.join(format!("{why}-{}.json", now_ms()))).ok();
        }
    }
}
