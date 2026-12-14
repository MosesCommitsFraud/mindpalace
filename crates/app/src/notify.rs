//! Native Windows notifications (electron/reminders.ts show / showSummary / testNotification): WinRT toasts with
//! "Erledigt" and a "Später" choice box, the AppUserModelID (dev vs installed) and the toast icon.
//! Toast activations arrive on a WinRT thread and are handed to the app through a channel (`take_events`).

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::OnceLock;

/// What the user did with a reminder toast.
#[derive(Debug, Clone, PartialEq)]
pub enum ToastAction {
    Open,
    Done,
    /// Index into `reminders::NOTIFICATION_SNOOZE`.
    Snooze(usize),
}

#[derive(Debug, Clone)]
pub struct ToastEvent {
    pub entry_id: String,
    pub topic_id: Option<String>,
    pub action: ToastAction,
}

fn channel_pair() -> &'static (Mutex<Sender<ToastEvent>>, Mutex<Receiver<ToastEvent>>) {
    static C: OnceLock<(Mutex<Sender<ToastEvent>>, Mutex<Receiver<ToastEvent>>)> = OnceLock::new();
    C.get_or_init(|| {
        let (tx, rx) = channel();
        (Mutex::new(tx), Mutex::new(rx))
    })
}

fn send(ev: ToastEvent) {
    if let Ok(tx) = channel_pair().0.lock() {
        let _ = tx.send(ev);
    }
}

/// Activations since the last call (polled by the main window).
pub fn take_events() -> Vec<ToastEvent> {
    channel_pair().1.lock().map(|rx| rx.try_iter().collect()).unwrap_or_default()
}

/// A dev build (target\debug or target\release) gets its own id, like Electron's "app.mindpalace.desktop.dev",
/// so its toasts and taskbar button are not grouped under the installed app.
pub fn app_id() -> &'static str {
    let dev = std::env::current_exe().ok().is_some_and(|p| p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("target")));
    if dev { "app.mindpalace.desktop.dev" } else { "app.mindpalace.desktop" }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::{IPropertyValue, TypedEventHandler};
    use windows::UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager};
    use windows::core::{HSTRING, IInspectable, Interface, h};

    /// Shown toasts, kept alive so their Activated handlers stay registered (electron/reminders.ts `live`).
    struct Live(Vec<ToastNotification>);
    // WinRT toast objects are agile; they are only stored here, never used across threads in a way that matters.
    unsafe impl Send for Live {}
    static LIVE: Mutex<Live> = Mutex::new(Live(Vec::new()));

    /// Process id for the taskbar and a registry entry (display name + icon) so an unpackaged exe may show toasts.
    pub fn init() {
        let id = app_id();
        unsafe {
            let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id));
        }
        let icon = icon_path();
        if let Ok(key) = windows_registry::CURRENT_USER.create(format!("Software\\Classes\\AppUserModelId\\{id}")) {
            let _ = key.set_string("DisplayName", if id.ends_with(".dev") { "Mindpalace (Dev)" } else { "Mindpalace" });
            if let Some(p) = icon {
                let _ = key.set_string("IconUri", p.to_string_lossy().as_ref());
            }
        }
    }

    fn icon_path() -> Option<std::path::PathBuf> {
        const PNG: &[u8] = include_bytes!("../../../build/icon.png");
        let dir = mindpalace_core::settings::user_data_dir();
        let p = dir.join("toast-icon.png");
        if std::fs::metadata(&p).map(|m| m.len() as usize != PNG.len()).unwrap_or(true) {
            std::fs::create_dir_all(&dir).ok()?;
            std::fs::write(&p, PNG).ok()?;
        }
        Some(p)
    }

    fn activation(insp: &Option<IInspectable>) -> (String, Option<String>) {
        let Some(args) = insp.as_ref().and_then(|i| i.cast::<ToastActivatedEventArgs>().ok()) else { return (String::new(), None) };
        let arguments = args.Arguments().map(|a| a.to_string()).unwrap_or_default();
        let choice = args
            .UserInput()
            .ok()
            .and_then(|set| set.Lookup(h!("snooze")).ok())
            .and_then(|v| v.cast::<IPropertyValue>().ok())
            .and_then(|v| v.GetString().ok())
            .map(|s| s.to_string());
        (arguments, choice)
    }

    fn show_xml(xml: &str, on_activate: impl Fn(String, Option<String>) + Send + 'static) -> Result<(), String> {
        let doc = XmlDocument::new().map_err(|e| e.to_string())?;
        doc.LoadXml(&HSTRING::from(xml)).map_err(|e| e.to_string())?;
        let toast = ToastNotification::CreateToastNotification(&doc).map_err(|e| e.to_string())?;
        toast
            .Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, insp| {
                let (args, choice) = activation(&insp);
                on_activate(args, choice);
                Ok(())
            }))
            .map_err(|e| e.to_string())?;
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id())).map_err(|e| e.to_string())?;
        notifier.Show(&toast).map_err(|e| e.to_string())?;
        if let Ok(mut live) = LIVE.lock() {
            live.0.push(toast);
            let n = live.0.len();
            if n > 40 {
                live.0.drain(..n - 40);
            }
        }
        Ok(())
    }

    fn texts(title: &str, body: &str) -> String {
        let mut s = format!("<text>{}</text>", xml_escape(title));
        if !body.is_empty() {
            s += &format!("<text>{}</text>", xml_escape(body));
        }
        s
    }

    pub fn show_reminder(entry_id: &str, topic_id: Option<&str>, title: &str, body: &str) -> Result<(), String> {
        let choices: String = mindpalace_core::reminders::notification_snooze()
            .iter()
            .enumerate()
            .map(|(i, l)| format!(r#"<selection id="{i}" content="{}"/>"#, xml_escape(l)))
            .collect();
        let xml = format!(
            r#"<toast launch="open"><visual><binding template="ToastGeneric">{}</binding></visual><actions><input id="snooze" type="selection" defaultInput="0">{choices}</input><action content="{}" arguments="done"/><action content="{}" arguments="snooze" hint-inputId="snooze"/></actions></toast>"#,
            texts(title, body),
            tr!("Erledigt", "Done"),
            tr!("Später", "Later")
        );
        let (eid, tid) = (entry_id.to_string(), topic_id.map(str::to_string));
        show_xml(&xml, move |args, choice| {
            let action = match args.as_str() {
                "done" => ToastAction::Done,
                "snooze" => ToastAction::Snooze(choice.and_then(|c| c.parse().ok()).unwrap_or(0)),
                _ => ToastAction::Open,
            };
            send(ToastEvent { entry_id: eid.clone(), topic_id: tid.clone(), action });
        })
    }

    pub fn show_plain(title: &str, body: &str, open: Option<(String, Option<String>)>) -> Result<(), String> {
        let xml = format!(r#"<toast launch="open"><visual><binding template="ToastGeneric">{}</binding></visual></toast>"#, texts(title, body));
        show_xml(&xml, move |_, _| {
            if let Some((eid, tid)) = &open {
                send(ToastEvent { entry_id: eid.clone(), topic_id: tid.clone(), action: ToastAction::Open });
            }
        })
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn init() {}
    pub fn show_reminder(_: &str, _: Option<&str>, _: &str, _: &str) -> Result<(), String> {
        Err(tr!("Benachrichtigungen gibt es nur unter Windows.", "Notifications are only available on Windows.").into())
    }
    pub fn show_plain(_: &str, _: &str, _: Option<(String, Option<String>)>) -> Result<(), String> {
        Err(tr!("Benachrichtigungen gibt es nur unter Windows.", "Notifications are only available on Windows.").into())
    }
}

pub use imp::{init, show_plain, show_reminder};

/// Settings › Benachrichtigungen › Testen.
pub fn test() -> Result<(), String> {
    show_plain("Mindpalace", tr!("So sehen Erinnerungen aus. Klick öffnet den Eintrag.", "This is what reminders look like. A click opens the entry."), None)
}
