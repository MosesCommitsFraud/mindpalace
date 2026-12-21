//! Single instance (electron/main.ts requestSingleInstanceLock + "second-instance"): a second launch hands over to
//! the running app and exits; "--quick-capture" opens the quick-capture window there, otherwise the main window
//! comes to front. Only for the installed app: dev builds (target\…) stay multi-instance so test runs and a dev
//! window can run side by side.

/// What a second launch asked the running instance for.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Share(String),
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

    #[test]
    fn handover_between_processes() {
        const CHILD: &str = "MINDPALACE_TEST_HANDOVER_ID";
        let link = format!("mindpalace://entry/v1/{}", "a".repeat(7900));
        if let Ok(id) = std::env::var(CHILD) {
            assert!(claim_named(&id, Some(&link)).unwrap().is_none());
            return;
        }
        let id = format!("mindpalace.test.{}", std::process::id());
        let rx = claim_named(&id, None).unwrap().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "instance::imp::handover_between_processes"])
            .env(CHILD, id).status().unwrap();
        assert!(status.success());
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap(), Request::Share(link));
    }

    fn names(id: &str) -> (HSTRING, HSTRING, HSTRING) {
        (HSTRING::from(format!("Local\\{id}.instance")), HSTRING::from(format!("Local\\{id}.show")), HSTRING::from(format!("Local\\{id}.quick")))
    }

    /// Ok(Some(rx)) = first instance (requests arrive on rx); Ok(None) = handed over, the caller exits;
    /// Err = no single-instance handling (dev build or the OS refused).
    pub fn claim(link: Option<&str>) -> Result<Option<Receiver<Request>>, ()> {
        if crate::notify::app_id().ends_with(".dev") {
            return Err(());
        }
        claim_named(crate::notify::app_id(), link)
    }

    fn claim_named(id: &str, link: Option<&str>) -> Result<Option<Receiver<Request>>, ()> {
        let quick = std::env::args().any(|a| a == "--quick-capture");
        let (m, show_n, quick_n) = names(id);
        use std::io::{Read, Write};
        use std::os::windows::io::FromRawHandle;
        use windows::Win32::System::Mailslots::CreateMailslotW;
        let slot = format!(r"\\.\mailslot\{id}.share");
        unsafe {
            let mutex = CreateMutexW(None, false, &m).map_err(|_| ())?;
            let existed = GetLastError() == ERROR_ALREADY_EXISTS;
            let show = CreateEventW(None, false, false, &show_n).map_err(|_| ())?;
            let quick_ev = CreateEventW(None, false, false, &quick_n).map_err(|_| ())?;
            if existed {
                if let Some(link) = link {
                    // The first instance may still be starting up.
                    for _ in 0..20 {
                        if let Ok(mut file) = std::fs::OpenOptions::new().write(true).open(&slot)
                            && file.write_all(link.as_bytes()).is_ok()
                        {
                            return Ok(None);
                        }
                        std::thread::sleep(std::time::Duration::from_millis(25));
                    }
                    // Never start a competing writer for the same workspace.
                    let _ = SetEvent(show);
                    return Ok(None);
                }
                let _ = SetEvent(if quick { quick_ev } else { show });
                return Ok(None);
            }
            let _ = mutex; // the handle is never closed: held for the whole run
            let (tx, rx) = channel();
            // Local message handoff without temporary files or clipboard changes.
            if let Ok(handle) = CreateMailslotW(&HSTRING::from(slot), 32768, INFINITE, None) {
                let mut file = std::fs::File::from_raw_handle(handle.0);
                let sender = tx.clone();
                std::thread::spawn(move || {
                    let mut buf = [0; 32768];
                    while let Ok(n) = file.read(&mut buf) {
                        if n == 0 { break; }
                        if let Ok(link) = std::str::from_utf8(&buf[..n])
                            && sender.send(Request::Share(link.into())).is_err()
                        {
                            break;
                        }
                    }
                });
            }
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
    pub fn claim(_link: Option<&str>) -> Result<Option<std::sync::mpsc::Receiver<super::Request>>, ()> {
        Err(())
    }
}

pub use imp::claim;
