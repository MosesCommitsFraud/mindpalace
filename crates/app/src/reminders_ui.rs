//! Reminders (Reminders.tsx + electron/reminders.ts): the scheduler that shows due reminders as Windows
//! notifications (checked every 30 s, missed ones caught up at start), the notification actions, the bell chip
//! and recurrence mark on entry rows and the "Erinnern" menu items.

use crate::history::ToastKind;
use crate::notify::{self, ToastAction, ToastEvent};
use crate::select::{MenuEntry, menu_keyed};
use crate::state::Selection;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use chrono::{Local, TimeZone, Timelike};
use gpui_kit::*;
use mindpalace_core::model::Entry;
use mindpalace_core::reminders::{self, MAX_LATE_MS};
use mindpalace_core::time;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_secs(30);
/// More due at once (after a long sleep) are folded into one summary notification.
const MAX_INDIVIDUAL: usize = 4;

pub struct ReminderState {
    fired: HashMap<String, i64>,
    last_tick: Option<Instant>,
    pub window: Option<AnyWindowHandle>,
}

impl Default for ReminderState {
    fn default() -> Self {
        Self { fired: reminders::load_fired(), last_tick: None, window: None }
    }
}

fn clock(ts: i64) -> String {
    Local.timestamp_millis_opt(ts).single().map(|t| format!("{}:{:02}", t.hour(), t.minute())).unwrap_or_default()
}

/// Reminders.tsx shortWhen: today / tomorrow with the time, otherwise "8. Dez.".
fn short_when(ts: i64) -> String {
    let s = reminders::format_reminder(ts, time::now_ms());
    if s.starts_with("heute") || s.starts_with("morgen") {
        return s;
    }
    Local.timestamp_millis_opt(ts).single().map(|t| time::format_day_month(t.date_naive())).unwrap_or(s)
}

impl Workspace {
    /// Called once from `Workspace::new`: remembers the window, polls notification clicks and ticks the scheduler.
    pub fn start_reminders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reminders.window = Some(window.window_handle());
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let alive = this
                    .update(cx, |this, cx| {
                        for ev in notify::take_events() {
                            this.on_toast(ev, cx);
                        }
                        if this.reminders.last_tick.is_none_or(|t| t.elapsed() >= TICK) {
                            this.reminders.last_tick = Some(Instant::now());
                            this.reminder_tick();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    /// electron/reminders.ts tick: shows what is due and not shown yet; very old ones are only marked.
    fn reminder_tick(&mut self) {
        if self.settings.data_dir().is_none() {
            return;
        }
        let now = time::now_ms();
        let schedule = reminders::build_schedule(&self.data);
        let (fire, silent) = reminders::select_due_reminders(&schedule, &self.reminders.fired, now, MAX_LATE_MS);
        if fire.is_empty() && silent.is_empty() {
            return;
        }
        for it in fire.iter().chain(silent.iter()) {
            self.reminders.fired.insert(reminders::reminder_key(&it.entry_id, it.at), now);
        }
        if self.settings.notifications_enabled() {
            for it in fire.iter().take(MAX_INDIVIDUAL) {
                if let Err(e) = notify::show_reminder(&it.entry_id, it.topic_id.as_deref(), &it.title, &it.body) {
                    eprintln!("[reminders] notification failed: {e}");
                }
            }
            if fire.len() > MAX_INDIVIDUAL {
                let rest = &fire[MAX_INDIVIDUAL..];
                let body = rest.iter().take(4).map(|i| i.title.as_str()).collect::<Vec<_>>().join("\n");
                let _ = notify::show_plain(&trf!("{} weitere Erinnerungen", "{} more reminders", rest.len()), &body, Some((rest[0].entry_id.clone(), rest[0].topic_id.clone())));
            }
        }
        reminders::save_fired(&mut self.reminders.fired, now);
    }

    /// Reminders.tsx useReminderSync onAction.
    fn on_toast(&mut self, ev: ToastEvent, cx: &mut Context<Self>) {
        if !self.data.entries.iter().any(|e| e.id == ev.entry_id) {
            return;
        }
        match ev.action {
            ToastAction::Done => self.complete_from_reminder(&ev.entry_id, cx),
            ToastAction::Snooze(i) => self.set_reminder(&ev.entry_id, Some(reminders::notification_snooze_until(i, time::now_ms())), cx),
            ToastAction::Open => {
                if let Some(h) = self.reminders.window {
                    let _ = cx.update_window(h, |_, window, _| window.activate_window());
                }
                self.settings_open = false;
                self.select(ev.topic_id.map(Selection::Topic).unwrap_or(Selection::Unsorted), cx);
                self.expanded.insert(ev.entry_id);
                cx.notify();
            }
        }
    }

    /// actions.ts setReminder.
    pub fn set_reminder(&mut self, id: &str, at: Option<i64>, cx: &mut Context<Self>) {
        let Some(e) = self.data.entries.iter().find(|e| e.id == id) else { return };
        let label = match at {
            Some(t) => trf!("Erinnerung {}", "Reminder {}", reminders::format_reminder(t, time::now_ms())),
            None => trf!("Erinnerung für „{}“ entfernt", "Reminder for “{}” removed", e.title),
        };
        let id = id.to_string();
        self.commit_toast(
            label,
            move |d| {
                if let Some(x) = d.entries.iter_mut().find(|x| x.id == id) {
                    x.remind_at = at;
                    x.updated_at = time::now_ms();
                }
            },
            cx,
        );
    }

    /// actions.ts completeFromReminder: an open task is checked off, a thought loses its reminder.
    pub fn complete_from_reminder(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(e) = self.data.entries.iter().find(|e| e.id == id) else { return };
        if e.is_task() && !e.done {
            self.toggle_done(id, cx);
        } else if !e.is_task() {
            self.set_reminder(id, None, cx);
        }
    }

    /// Reminders.tsx ReminderMenuItems ("Erinnern" group, Benutzerdefiniert …, Erinnerung entfernen).
    pub fn reminder_menu(&self, e: &Entry) -> Vec<MenuEntry> {
        if e.is_task() && e.done {
            return vec![];
        }
        let now = time::now_ms();
        let mut v = vec![MenuEntry::Label(tr!("Erinnern", "Remind me").into())];
        for (label, until) in reminders::snooze_options(now) {
            let detail = match Local.timestamp_millis_opt(until).single() {
                Some(t) if label.starts_with(tr!("Morgen", "Tomorrow")) => time::weekday_short(t.date_naive()).to_string(),
                Some(t) if label.starts_with(tr!("Montag", "Monday")) => time::format_day_month(t.date_naive()),
                _ => clock(until),
            };
            let id = e.id.clone();
            v.push(MenuEntry::item("bell", label, move |ws, cx| ws.set_reminder(&id, Some(until), cx)).detail(detail).no_icon());
        }
        v.push(MenuEntry::Separator);
        let id = e.id.clone();
        v.push(MenuEntry::item_win("calendar-clock", tr!("Benutzerdefiniert …", "Custom …"), move |ws, w, cx| ws.start_edit(&id, w, cx)));
        if let Some(r) = e.remind_at {
            let id = e.id.clone();
            v.push(MenuEntry::item("bell-off", tr!("Erinnerung entfernen", "Remove reminder"), move |ws, cx| ws.set_reminder(&id, None, cx)).detail(reminders::format_reminder(r, now)));
        }
        v.push(MenuEntry::Separator);
        v
    }

    /// Reminders.tsx ReminderBell + RecurrenceMark for the row's meta line (upcoming reminders only).
    pub fn reminder_marks(&self, e: &Entry, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        let mut out = vec![];
        let now = time::now_ms();
        if let Some(r) = e.remind_at.filter(|r| *r > now && !(e.is_task() && e.done) && !e.archived) {
            let hover = t.accent;
            let trigger = div()
                .id(SharedString::from(format!("bell-{}", e.id)))
                .flex()
                .h_5()
                .flex_shrink_0()
                .items_center()
                .gap_1()
                .px_1()
                .rounded(px(4.))
                .cursor_pointer()
                .mono()
                .t_px(12., 16.)
                .text_color(t.muted_foreground)
                .hover(move |s| s.bg(hover))
                .child(lucide("bell").size_3())
                .child(short_when(r));
            let mut items = self.reminder_menu(e);
            items.pop(); // trailing separator
            out.push(menu_keyed(SharedString::from(format!("bellm-{}", e.id)), Some(format!("entry:{}", e.id)), trigger, items, rems(14.), cx).into_any_element());
        }
        if e.recurrence.is_some() && !e.done {
            out.push(div().flex().h_5().flex_shrink_0().items_center().text_color(t.faint).child(lucide("repeat").size_3()).into_any_element());
        }
        out
    }

    /// Settings › Benachrichtigungen › Testen.
    pub fn test_notification(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = notify::test() {
            self.show_toast(trf!("Dieses System unterstützt keine Benachrichtigungen ({e}).", "This system does not support notifications ({e})."), ToastKind::Plain, cx);
        }
    }
}
