//! Single instance (electron/main.ts requestSingleInstanceLock + "second-instance"): a second launch hands over to
//! the running app and exits; "--quick-capture" opens the quick-capture window there, otherwise the main window
//! comes to front. Only for the installed app: dev builds (target\…) stay multi-instance so test runs and a dev
//! window can run side by side.

/// What a second launch asked the running instance for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Request {
    Show,
    Quick,
}

#[cfg(windows)]
mod imp {
    use super::Request;
    use std::sync::mpsc::{Receiver, channel};
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForMultipleObjects};
    use windows::core::HSTRING;

    fn names() -> (HSTRING, HSTRING, HSTRING) {
        let id = crate::notify::app_id();
        (HSTRING::from(format!("Local\\{id}.instance")), HSTRING::from(format!("Local\\{id}.show")), HSTRING::from(format!("Local\\{id}.quick")))
    }

    /// Ok(Some(rx)) = first instance (requests arrive on rx); Ok(None) = handed over, the caller exits;
    /// Err = no single-instance handling (dev build or the OS refused).
    pub fn claim() -> Result<Option<Receiver<Request>>, ()> {
        if crate::notify::app_id().ends_with(".dev") {
            return Err(());
        }
        let quick = std::env::args().any(|a| a == "--quick-capture");
        let (m, show_n, quick_n) = names();
        unsafe {
            let mutex = CreateMutexW(None, false, &m).map_err(|_| ())?;
            let existed = GetLastError() == ERROR_ALREADY_EXISTS;
            let show = CreateEventW(None, false, false, &show_n).map_err(|_| ())?;
            let quick_ev = CreateEventW(None, false, false, &quick_n).map_err(|_| ())?;
            if existed {
                let _ = SetEvent(if quick { quick_ev } else { show });
                return Ok(None);
            }
            let _ = mutex; // the handle is never closed: held for the whole run
            let (tx, rx) = channel();
            let (s, q) = (show.0 as usize, quick_ev.0 as usize);
            std::thread::spawn(move || {
                let handles = [HANDLE(s as _), HANDLE(q as _)];
                loop {
                    let r = WaitForMultipleObjects(&handles, false, INFINITE);
                    let req = if r == WAIT_OBJECT_0 {
                        Request::Show
                    } else if r.0 == WAIT_OBJECT_0.0 + 1 {
                        Request::Quick
                    } else {
                        break;
                    };
                    if tx.send(req).is_err() {
                        break;
                    }
                }
            });
            Ok(Some(rx))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn claim() -> Result<Option<std::sync::mpsc::Receiver<super::Request>>, ()> {
        Err(())
    }
}

pub use imp::claim;
