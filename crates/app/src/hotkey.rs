//! Global hotkey (electron/main.ts registerHotkey): an Electron accelerator from settings.globalHotkey
//! ("Alt+Shift+N", "CommandOrControl+Shift+Space", "" = off) toggles the quick-capture window.

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::str::FromStr;

pub struct Hotkey {
    manager: Option<GlobalHotKeyManager>,
    current: Option<(String, HotKey)>,
}

/// Electron accelerator → global-hotkey syntax.
fn translate(accel: &str) -> String {
    accel
        .split('+')
        .map(|t| match t.trim().to_ascii_lowercase().as_str() {
            "commandorcontrol" | "cmdorctrl" | "ctrl" | "control" => "control".to_string(),
            "option" | "altgr" => "alt".to_string(),
            "return" => "enter".to_string(),
            "esc" => "escape".to_string(),
            "plus" => "equal".to_string(),
            _ => t.trim().to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

impl Hotkey {
    pub fn new() -> Self {
        // must be created on the thread that runs the message loop (GPUI's main thread)
        let manager = GlobalHotKeyManager::new().map_err(|e| eprintln!("[hotkey] unavailable: {e}")).ok();
        Self { manager, current: None }
    }

    /// (Re-)registers `accel`; returns a user-facing error text when the combination is taken or invalid.
    pub fn set(&mut self, accel: &str) -> Result<(), String> {
        let Some(m) = &self.manager else { return Err(tr!("Globale Tastenkürzel sind nicht verfügbar.", "Global shortcuts are not available.").into()) };
        if self.current.as_ref().is_some_and(|(a, _)| a == accel) {
            return Ok(());
        }
        if let Some((_, hk)) = self.current.take() {
            let _ = m.unregister(hk);
        }
        if accel.trim().is_empty() {
            return Ok(());
        }
        let hk = HotKey::from_str(&translate(accel)).map_err(|e| trf!("Ungültiges Tastenkürzel {accel}: {e}", "Invalid shortcut {accel}: {e}"))?;
        m.register(hk).map_err(|e| trf!("{accel} ist schon belegt ({e})", "{accel} is already taken ({e})"))?;
        self.current = Some((accel.to_string(), hk));
        Ok(())
    }

    /// True when the registered hotkey was pressed since the last call.
    pub fn pressed(&self) -> bool {
        let Some((_, hk)) = &self.current else {
            while GlobalHotKeyEvent::receiver().try_recv().is_ok() {}
            return false;
        };
        let mut hit = false;
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.id == hk.id() && ev.state == HotKeyState::Pressed {
                hit = true;
            }
        }
        hit
    }
}

#[cfg(test)]
mod tests {
    #[::core::prelude::v1::test]
    fn electron_accelerators_parse() {
        for a in ["Alt+Shift+N", "CommandOrControl+Shift+Space", "Ctrl+Alt+M"] {
            assert!(global_hotkey::hotkey::HotKey::from_str(&super::translate(a)).is_ok(), "{a}");
        }
    }
    use std::str::FromStr;
}
