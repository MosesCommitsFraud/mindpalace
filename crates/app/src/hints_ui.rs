//! Hints above the entry list (MainView.tsx Hints / DuplicatesHint) and the AI actions on an entry
//! (EntryRow.tsx suggestSteps / structure). The logic lives in mindpalace_core::hints; this file draws the bars and
//! runs the provider calls in the background like summary.rs.

use crate::state::Selection;
use crate::theme::{ActiveTokens as _, Tokens};
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::hints::{self, DuplicatePair, MergeAiResult, Structured};
use mindpalace_core::model::Entry;
use mindpalace_core::{ai, providers::Task, run_ai, time};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EntryJob {
    Steps,
    Structure,
}

#[derive(Default)]
pub struct HintsUi {
    /// "Ansehen" on the stale hint: the list shows only stale thoughts (view.ts staleOnly).
    pub stale_only: bool,
    /// Entries with an AI request in flight.
    pub busy: HashMap<String, EntryJob>,
    /// "Strukturiere i von n …" while the hint structures all long thoughts.
    pub bulk: Option<(usize, usize)>,
    /// The duplicates list is unfolded.
    pub dups_open: bool,
    /// Pair key being merged.
    pub merging: Option<String>,
    pub duplicates: std::cell::RefCell<hints::DuplicateCache>,
}

/// HintBar: rounded-xl hairline card, icon, text, actions at the end. `info` is the slightly lifted tone.
fn hint_bar(t: &Tokens, icon: &str, info: bool) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x_3()
        .gap_y_2()
        .rounded(px(10.))
        .border_1()
        .border_color(if info { a(t.foreground, 0.16) } else { t.border })
        .bg(t.card)
        .shadow(plate_shadow(t))
        .px(rems(0.875))
        .py(rems(0.625))
        .t_sm()
        .text_color(t.foreground)
        .child(lucide(icon).size_4().flex_shrink_0().text_color(if info { t.foreground } else { t.muted_foreground }))
}

fn actions() -> Div {
    div().flex().flex_wrap().items_center().gap_1()
}

/// A small turning loader (Spinner).
pub fn spinner(id: impl Into<ElementId>, size: Rems, t: &Tokens) -> impl IntoElement {
    // Hex dots instead of a turning ring
    crate::ui::dot_loader(id, (size.0 * crate::REM * 0.22).max(2.5), t)
}

impl Workspace {
    /// The active provider is switched on (EntryRow aiAvailable / MainView aiOn).
    pub fn ai_on(&self) -> bool {
        self.settings.provider(self.settings.active_provider()).enabled
    }

    /// Snooze key of the stale hint: the topic id or the view ("all", "unsorted").
    fn hint_key(&self) -> Option<String> {
        match &self.selection {
            Selection::Topic(id) => Some(id.clone()),
            Selection::All => Some("all".into()),
            Selection::Unsorted => Some("unsorted".into()),
            _ => None,
        }
    }

    pub fn is_stale(&self, e: &Entry) -> bool {
        hints::is_stale(e, self.ui.stale_days, time::now_ms())
    }

    /// The hints for the current view, None when there is nothing to say.
    pub fn render_hints(&self, base: &[&Entry], cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.search.trim().is_empty() {
            return None;
        }
        let key = self.hint_key()?;
        let t = cx.tokens().clone();
        let now = time::now_ms();
        let ai_on = self.ai_on();
        let stale: Vec<String> = base.iter().filter(|e| hints::is_stale(e, self.ui.stale_days, now)).map(|e| e.id.clone()).collect();
        let snoozed = hints::stale_snoozed(&self.data, &key, now);
        let longs: Vec<String> = base.iter().filter(|e| hints::is_long_thought(e)).map(|e| e.id.clone()).collect();
        let adopt = hints::adoptable_assignees(&self.data);
        let dups = self.hints.duplicates.borrow_mut().pairs(base, &self.data, 10);
        let only_archived = match &self.selection {
            Selection::Topic(id) => hints::folder_only_archived(&self.data, id).then(|| id.clone()),
            _ => None,
        };
        let stale_only = self.hints.stale_only;
        let show_stale = !stale.is_empty() && !snoozed && !stale_only;
        let show_long = !longs.is_empty() && ai_on;
        if only_archived.is_none() && !show_stale && !stale_only && !show_long && adopt.is_empty() && dups.is_empty() {
            return None;
        }
        let mut col = div().flex().flex_col().gap_2();

        if let Some(id) = only_archived {
            let name = self.data.topic(&id).map(|t| t.name.clone()).unwrap_or_default();
            col = col.child(
                hint_bar(&t, "archive", false)
                    .child(div().min_w_0().flex_1().child(trf!("„{name}“ enthält jetzt nur noch Archiviertes.", "“{name}” now contains only archived entries.")))
                    .child(actions().child(button("hint-archive-folder", BtnVariant::Outline, BtnSize::Xs, cx).child(tr!("Ordner archivieren", "Archive folder")).on_click(cx.listener(move |ws, _, _, cx| ws.archive_topic(&id, cx))))),
            );
        }

        if show_stale {
            let n = stale.len();
            let days = self.ui.stale_days;
            let trigger = div()
                .id("stale-days")
                .flex()
                .h_6()
                .items_center()
                .gap_0p5()
                .px_1p5()
                .rounded_md()
                .cursor_pointer()
                .semibold()
                .text_color(t.foreground)
                .hover(|s| s.bg(t.accent))
                .child(days.to_string())
                .child(lucide("chevron-down").size_3().text_color(t.muted_foreground));
            let pick = crate::select::select(
                "stale-days-p",
                trigger,
                rems(6.),
                hints::STALE_DAY_CHOICES.iter().map(|d| crate::select::SelectOption::new(d.to_string(), d.to_string())).collect(),
                &days.to_string(),
                |ws, v, cx| {
                    let v = v.parse().unwrap_or(60);
                    ws.update_ui(|u| u.stale_days = v, cx);
                },
                cx,
            );
            let (ids, k) = (stale.clone(), key.clone());
            col = col.child(
                hint_bar(&t, "archive", false)
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .child(trf!("{n} {} seit über", "{n} {} unchanged for over", if n == 1 { tr!("Gedanke", "thought") } else { tr!("Gedanken", "thoughts") }))
                            .child(pick)
                            .child(tr!("Tagen unverändert", "days")),
                    )
                    .child(
                        actions()
                            .child(button("stale-archive", BtnVariant::Outline, BtnSize::Xs, cx).child(tr!("Archivieren", "Archive")).on_click(cx.listener(move |ws, _, _, cx| ws.archive_entries(ids.clone(), cx))))
                            .child(button("stale-view", BtnVariant::Ghost, BtnSize::Xs, cx).child(tr!("Ansehen", "View")).on_click(cx.listener(|ws, _, _, cx| {
                                ws.hints.stale_only = true;
                                cx.notify();
                            })))
                            .child(button("stale-snooze", BtnVariant::GhostMuted, BtnSize::Xs, cx).child(tr!("Nicht jetzt", "Not now")).on_click(cx.listener(move |ws, _, _, cx| {
                                let k = k.clone();
                                ws.commit(tr!("Hinweis für 14 Tage ausgeblendet", "Hint hidden for 14 days"), move |d| hints::snooze_stale_hint(d, &k, 14, time::now_ms()), cx);
                            }))),
                    ),
            );
        }

        if stale_only {
            let ids: Vec<String> = base.iter().map(|e| e.id.clone()).collect();
            col = col.child(
                hint_bar(&t, "archive", true)
                    .child(div().min_w_0().flex_1().child(trf!("Nur Gedanken, die seit über {} Tagen unverändert sind.", "Only thoughts unchanged for over {} days.", self.ui.stale_days)))
                    .child(
                        actions()
                            .child(button("stale-all", BtnVariant::Outline, BtnSize::Xs, cx).child(tr!("Alle archivieren", "Archive all")).on_click(cx.listener(move |ws, _, _, cx| {
                                ws.hints.stale_only = false;
                                ws.archive_entries(ids.clone(), cx);
                            })))
                            .child(button("stale-close", BtnVariant::Ghost, BtnSize::Xs, cx).child(lucide("x").size_3p5()).child(tr!("Schließen", "Close")).on_click(cx.listener(|ws, _, _, cx| {
                                ws.hints.stale_only = false;
                                cx.notify();
                            }))),
                    ),
            );
        }

        if show_long {
            let n = longs.len();
            let bulk = self.hints.bulk;
            let text = match bulk {
                Some((i, n)) => trf!("Strukturiere {i} von {n} …", "Outlining {i} of {n} …"),
                None => trf!("{n} {} als Fließtext", "{n} {} in one block of text", if n == 1 { tr!("langer Gedanke", "long thought") } else { tr!("lange Gedanken", "long thoughts") }),
            };
            col = col.child(
                hint_bar(&t, "list-tree", true).child(div().min_w_0().flex_1().child(text)).child(
                    actions().child(
                        button("long-structure", BtnVariant::Outline, BtnSize::Xs, cx)
                            .when(bulk.is_some(), |b| b.opacity(0.6).child(spinner("long-spin", rems(0.75), &t)))
                            .when(bulk.is_none(), |b| b.child(lucide("list-checks").size_3p5()))
                            .child(tr!("Strukturieren", "Outline"))
                            .on_click(cx.listener(move |ws, _, _, cx| ws.structure_all(longs.clone(), cx))),
                    ),
                ),
            );
        }

        if !dups.is_empty() {
            col = col.child(self.duplicates_hint(dups, ai_on, &t, cx));
        }

        if !adopt.is_empty() {
            let n = adopt.len();
            col = col.child(
                hint_bar(&t, "user-round", false)
                    .child(div().min_w_0().flex_1().child(trf!("{n} {} in Ordnern mit Bearbeiter-Kürzel.", "{n} {} in folders named after an assignee.", if n == 1 { tr!("Aufgabe liegt", "task is") } else { tr!("Aufgaben liegen", "tasks are") })))
                    .child(
                        actions()
                            .child(button("adopt", BtnVariant::Outline, BtnSize::Xs, cx).child(tr!("Bearbeiter übernehmen", "Assign them")).on_click(cx.listener(move |ws, _, _, cx| {
                                ws.commit_toast(trf!("Bearbeiter für {n} Aufgaben übernommen", "Assigned {n} tasks"), |d| {
                                    hints::adopt_assignees(d);
                                }, cx);
                            })))
                            .child(button("adopt-dismiss", BtnVariant::GhostMuted, BtnSize::Xs, cx).child(tr!("Nicht jetzt", "Not now")).on_click(cx.listener(|ws, _, _, cx| {
                                ws.commit(tr!("Hinweis ausgeblendet", "Hint hidden"), |d| d.assignee_adoption_dismissed = true, cx);
                            }))),
                    ),
            );
        }
        Some(col.into_any_element())
    }

    /// DuplicatesHint: count, "Duplikate ansehen" unfolds the pairs with "Zusammenführen" / "Ignorieren".
    fn duplicates_hint(&self, pairs: Vec<DuplicatePair>, ai_on: bool, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let open = self.hints.dups_open;
        let n = pairs.len();
        let all_keys: Vec<String> = pairs.iter().map(DuplicatePair::key).collect();
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_3()
            .gap_y_2()
            .px(rems(0.875))
            .py(rems(0.625))
            .child(lucide("git-merge").size_4().flex_shrink_0().text_color(t.muted_foreground))
            .child(div().min_w_0().flex_1().child(trf!("{n} {} in dieser Ansicht", "{n} {} in this view", if n == 1 { tr!("mögliches Duplikat", "possible duplicate") } else { tr!("mögliche Duplikate", "possible duplicates") })))
            .child(
                actions()
                    .child(
                        button("dups-toggle", BtnVariant::Outline, BtnSize::Xs, cx)
                            .child(lucide("chevron-down").size_3p5().when(!open, |i| i.rotate(radians(-std::f32::consts::FRAC_PI_2))))
                            .child(if open { tr!("Ausblenden", "Hide") } else { tr!("Duplikate ansehen", "View duplicates") })
                            .on_click(cx.listener(|ws, _, _, cx| {
                                ws.hints.dups_open = !ws.hints.dups_open;
                                cx.notify();
                            })),
                    )
                    .child(button("dups-ignore-all", BtnVariant::GhostMuted, BtnSize::Xs, cx).child(tr!("Alle ignorieren", "Ignore all")).on_click(cx.listener(move |ws, _, _, cx| {
                        let keys = all_keys.clone();
                        let label = if keys.len() == 1 { tr!("Duplikat-Hinweis ignoriert", "Duplicate ignored").to_string() } else { trf!("{} Duplikat-Hinweise ignoriert", "{} duplicates ignored", keys.len()) };
                        ws.commit_toast(label, move |d| hints::ignore_duplicates(d, &keys), cx);
                    }))),
            );
        let mut card = div()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .border_1()
            .border_color(t.border)
            .bg(t.card)
            .shadow(plate_shadow(&t))
            .t_sm()
            .text_color(t.foreground)
            .child(head);
        if open {
            let busy = self.hints.merging.clone();
            let mut list = div().flex().flex_col().border_t_1().border_color(a(t.border, 0.5));
            for (i, p) in pairs.iter().enumerate() {
                let key = p.key();
                let (Some(ea), Some(eb)) = (self.data.entries.iter().find(|e| e.id == p.a), self.data.entries.iter().find(|e| e.id == p.b)) else { continue };
                let titles = div().flex().min_w_0().flex_1().flex_col().gap_0p5().t_px(13., 18.).children([ea, eb].into_iter().map(|e| {
                    let id = e.id.clone();
                    let fg = t.foreground;
                    div()
                        .id(SharedString::from(format!("dup-{key}-{}", e.id)))
                        .flex()
                        .min_w_0()
                        .items_baseline()
                        .gap_2()
                        .cursor_pointer()
                        .hover(move |s| s.underline().text_color(fg))
                        .child(div().truncate().medium().child(e.title.clone()))
                        .child(div().flex_shrink_0().mono().t_px(12., 16.).text_color(t.faint).child(self.path_of(e)))
                        .on_click(cx.listener(move |ws, _, _, cx| ws.jump_to_entry(&id, cx)))
                }));
                let (a_id, b_id) = (p.a.clone(), p.b.clone());
                let ikey = key.clone();
                let merging_this = busy.as_deref() == Some(key.as_str());
                list = list.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x_3()
                        .gap_y_1p5()
                        .px(rems(0.875))
                        .py_2()
                        .when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.5)))
                        .child(titles)
                        .child(div().mono().t_px(12., 16.).text_color(t.faint).child(format!("{}%", (p.score * 100.).round() as i64)))
                        .child(
                            button(SharedString::from(format!("merge-{key}")), BtnVariant::Outline, BtnSize::Xs, cx)
                                .when(busy.is_some(), |b| b.opacity(0.6))
                                .child(if merging_this { spinner(SharedString::from(format!("merge-spin-{key}")), rems(0.75), t).into_any_element() } else { lucide("git-merge").size_3p5().into_any_element() })
                                .child(tr!("Zusammenführen", "Merge"))
                                .on_click(cx.listener(move |ws, _, _, cx| ws.merge_pair(&a_id, &b_id, ai_on, cx))),
                        )
                        .child(button(SharedString::from(format!("ignore-{key}")), BtnVariant::GhostMuted, BtnSize::Xs, cx).child(tr!("Ignorieren", "Ignore")).on_click(cx.listener(move |ws, _, _, cx| {
                            let k = ikey.clone();
                            ws.commit_toast(tr!("Duplikat-Hinweis ignoriert", "Duplicate ignored"), move |d| hints::ignore_duplicates(d, &[k]), cx);
                        }))),
                );
            }
            card = card.child(list);
        }
        card
    }

    /// "Zusammenführen": the older entry stays, the newer one is merged in (AI text when on) and goes to the trash.
    pub fn merge_pair(&mut self, a: &str, b: &str, ai_on: bool, cx: &mut Context<Self>) {
        if self.hints.merging.is_some() {
            return;
        }
        let (Some(ea), Some(eb)) = (self.data.entries.iter().find(|e| e.id == a), self.data.entries.iter().find(|e| e.id == b)) else { return };
        let (target, source) = hints::merge_order(ea, eb);
        let (tid, sid) = (target.id.clone(), source.id.clone());
        let prompt = ai::build_merge_prompt(target, source, &self.data.topic_path(target.topic_id.as_deref().unwrap_or("")));
        self.hints.merging = Some(hints::pair_key(a, b));
        cx.notify();
        let settings = self.settings.clone();
        cx.spawn(async move |this, cx| {
            let res = if ai_on { Some(cx.background_spawn(async move { run_ai::run_ai(&settings, Task::Merge, &prompt, &ai::merge_schema()) }).await) } else { None };
            this.update(cx, |ws, cx| {
                ws.hints.merging = None;
                let ai_res: Option<MergeAiResult> = match res {
                    Some(Ok(ok)) => serde_json::from_value(ok.data).ok(),
                    Some(Err(e)) => {
                        ws.show_toast(trf!("KI-Zusammenführen fehlgeschlagen, Texte wurden aneinandergehängt: {e}", "The AI couldn't merge them, so the texts were simply joined: {e}"), crate::history::ToastKind::Plain, cx);
                        None
                    }
                    None => None,
                };
                let (Some(t), Some(s)) = (ws.data.entries.iter().find(|e| e.id == tid), ws.data.entries.iter().find(|e| e.id == sid)) else {
                    cx.notify();
                    return;
                };
                let merged = hints::merge_patch(t, s, ai_res.as_ref(), time::now_ms());
                let label = trf!("In „{}“ zusammengeführt", "Merged into “{}”", merged.title);
                let sid = sid.clone();
                ws.commit_toast(label, move |d| hints::apply_merge(d, merged, &sid, time::now_ms()), cx);
            })
            .ok();
        })
        .detach();
    }

    /// "Unteraufgaben vorschlagen" (EntryRow suggestSteps): new steps are added as subtasks and the row unfolds.
    pub fn suggest_steps(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(e) = self.data.entries.iter().find(|e| e.id == id) else { return };
        if self.hints.busy.contains_key(id) {
            return;
        }
        let prompt = ai::build_steps_prompt(e, &self.path_of(e));
        self.run_entry_job(id, EntryJob::Steps, Task::Steps, prompt, ai::steps_schema(), cx);
    }

    /// "Strukturieren" (EntryRow structure): a long thought becomes a core sentence plus bullets.
    pub fn structure_entry(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(e) = self.data.entries.iter().find(|e| e.id == id) else { return };
        if self.hints.busy.contains_key(id) {
            return;
        }
        let prompt = ai::build_structure_prompt(e, &self.path_of(e));
        self.run_entry_job(id, EntryJob::Structure, Task::Structure, prompt, ai::structure_schema(), cx);
    }

    fn path_of(&self, e: &Entry) -> String {
        e.topic_id.as_deref().map(|t| self.data.topic_path(t)).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into())
    }

    fn run_entry_job(&mut self, id: &str, job: EntryJob, task: Task, prompt: String, schema: serde_json::Value, cx: &mut Context<Self>) {
        self.hints.busy.insert(id.to_string(), job);
        cx.notify();
        let settings = self.settings.clone();
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            let res = cx.background_spawn(async move { run_ai::run_ai(&settings, task, &prompt, &schema) }).await;
            this.update(cx, |ws, cx| {
                ws.hints.busy.remove(&id);
                let what = if job == EntryJob::Steps { tr!("Schritte vorschlagen", "Suggesting steps") } else { tr!("Strukturieren", "Outlining") };
                let ok = match res {
                    Ok(ok) => ok,
                    Err(e) => {
                        ws.show_toast(trf!("{what} fehlgeschlagen: {e}", "{what} failed: {e}"), crate::history::ToastKind::Plain, cx);
                        return;
                    }
                };
                let Some(e) = ws.data.entries.iter().find(|e| e.id == id) else { return };
                match job {
                    EntryJob::Steps => {
                        let steps = hints::new_steps(&ok.data, e);
                        if steps.is_empty() {
                            ws.show_toast(tr!("Keine neuen Schritte gefunden.", "No new steps found."), crate::history::ToastKind::Plain, cx);
                            return;
                        }
                        let label = trf!("{} {} zu „{}“", "{} {} for “{}”", steps.len(), if steps.len() == 1 { tr!("Unteraufgabe", "subtask") } else { tr!("Unteraufgaben", "subtasks") }, e.title);
                        let eid = id.clone();
                        ws.commit_toast(label, move |d| {
                            for s in &steps {
                                mindpalace_core::ops::add_subtask(d, &eid, s);
                            }
                        }, cx);
                    }
                    EntryJob::Structure => {
                        let Ok(r) = serde_json::from_value::<Structured>(ok.data) else {
                            ws.show_toast(tr!("Strukturieren fehlgeschlagen: unerwartete Antwort.", "Outlining failed: unexpected answer."), crate::history::ToastKind::Plain, cx);
                            return;
                        };
                        let label = trf!("„{}“ strukturiert", "Outlined “{}”", e.title);
                        let eid = id.clone();
                        ws.commit_toast(label, move |d| {
                            if let Some(x) = d.entries.iter_mut().find(|x| x.id == eid) {
                                hints::apply_structure(x, &r, time::now_ms());
                            }
                        }, cx);
                    }
                }
                ws.expanded.insert(id.clone());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The hint's "Strukturieren": one request after the other, one undoable step at the end.
    pub fn structure_all(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        if self.hints.bulk.is_some() || ids.is_empty() {
            return;
        }
        let jobs: Vec<(String, String)> = ids
            .iter()
            .filter_map(|id| self.data.entries.iter().find(|e| &e.id == id))
            .map(|e| (e.id.clone(), ai::build_structure_prompt(e, &self.path_of(e))))
            .collect();
        let n = jobs.len();
        self.hints.bulk = Some((0, n));
        cx.notify();
        let settings = self.settings.clone();
        cx.spawn(async move |this, cx| {
            let mut results: Vec<(String, Structured)> = vec![];
            for (i, (id, prompt)) in jobs.into_iter().enumerate() {
                if this.update(cx, |ws, cx| {
                    ws.hints.bulk = Some((i + 1, n));
                    cx.notify();
                }).is_err() {
                    return;
                }
                let s = settings.clone();
                let res = cx.background_spawn(async move { run_ai::run_ai(&s, Task::Structure, &prompt, &ai::structure_schema()) }).await;
                match res.map(|ok| serde_json::from_value::<Structured>(ok.data)) {
                    Ok(Ok(r)) => results.push((id, r)),
                    Ok(Err(e)) => {
                        let _ = this.update(cx, |ws, cx| ws.show_toast(trf!("Strukturieren abgebrochen: {e}", "Outlining stopped: {e}"), crate::history::ToastKind::Plain, cx));
                        break;
                    }
                    Err(e) => {
                        let _ = this.update(cx, |ws, cx| ws.show_toast(trf!("Strukturieren abgebrochen: {e}", "Outlining stopped: {e}"), crate::history::ToastKind::Plain, cx));
                        break;
                    }
                }
            }
            let _ = this.update(cx, |ws, cx| {
                ws.hints.bulk = None;
                if !results.is_empty() {
                    let label = trf!("{} Gedanken strukturiert", "Outlined {} thoughts", results.len());
                    ws.commit_toast(label, move |d| {
                        for (id, r) in &results {
                            if let Some(x) = d.entries.iter_mut().find(|x| &x.id == id) {
                                hints::apply_structure(x, r, time::now_ms());
                            }
                        }
                    }, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// EntryRow.tsx LinkChip: kind icon and title, click jumps to the entry; a hover cross removes the link.
    pub fn link_chip(&self, owner: &str, e: &Entry, unlink: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.tokens().clone();
        let group = SharedString::from(format!("link-{owner}-{}", e.id));
        let path = e.topic_id.as_deref().map(|x| self.data.topic_path(x)).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into());
        let tip = trf!("{} in {path}", "{} in {path}", if e.is_task() { tr!("Aufgabe", "Task") } else { tr!("Gedanke", "Thought") });
        let id = e.id.clone();
        let fg = t.foreground;
        let icon = if e.is_task() { if e.done { "circle-check" } else { "circle" } } else { "lightbulb" };
        div()
            .id(group.clone())
            .group(group.clone())
            .flex()
            .h_5()
            .max_w(rems(16.))
            .items_center()
            .gap_1()
            .rounded_sm()
            .border_1()
            .border_color(a(t.border, 0.7))
            .bg(if t.dark { a(t.input, 0.32) } else { t.background })
            .pl_1p5()
            .pr(if unlink { rems(0.125) } else { rems(0.375) })
            .t_px(12., 16.)
            .text_color(t.muted_foreground)
            .child(
                div()
                    .id(SharedString::from(format!("{group}-go")))
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .hover(move |s| s.text_color(fg))
                    .child(lucide(icon).size_3().flex_shrink_0())
                    .child(div().truncate().child(e.title.clone()))
                    .tip(tip)
                    .on_click(cx.listener(move |ws, _, _, cx| {
                        cx.stop_propagation();
                        ws.edit = None;
                        ws.jump_to_entry(&id, cx);
                    })),
            )
            .when(unlink, |d| {
                let (a_id, b_id) = (owner.to_string(), e.id.clone());
                let hover = t.accent;
                d.child(
                    div()
                        .id(SharedString::from(format!("{group}-x")))
                        .flex()
                        .size_4()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .opacity(0.)
                        .group_hover(group.clone(), |s| s.opacity(1.))
                        .hover(move |s| s.bg(hover))
                        .child(lucide("x").size_3())
                        .tip(tr!("Verknüpfung entfernen", "Remove link"))
                        .on_click(cx.listener(move |ws, _, _, cx| {
                            cx.stop_propagation();
                            ws.unlink_entries(&a_id, &b_id, cx);
                        })),
                )
            })
    }

    /// The link row under an entry (and in the editor): link icon plus one chip per linked entry.
    pub fn link_row(&self, e: &Entry, unlink: bool, cx: &mut Context<Self>) -> Option<Div> {
        let linked: Vec<&Entry> = e.links.iter().filter_map(|id| self.data.entries.iter().find(|x| &x.id == id)).collect();
        if linked.is_empty() {
            return None;
        }
        let t = cx.tokens().clone();
        Some(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(lucide("link-2").size_3().flex_shrink_0().text_color(t.muted_foreground))
                .children(linked.into_iter().map(|x| self.link_chip(&e.id, x, unlink, cx))),
        )
    }
}
