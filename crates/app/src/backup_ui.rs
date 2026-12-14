//! SidebarFooter.tsx: open the data folder, export a backup ZIP.

use crate::workspace::Workspace;
use gpui_kit::*;

impl Workspace {
    pub fn open_data_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = self.settings.data_dir() {
            cx.open_with_system(&dir);
        }
    }

    /// "Sicherung exportieren": asks where to save "Mindpalace <date>.zip".
    pub fn export_backup(&mut self, cx: &mut Context<Self>) {
        let (name, bytes) = match mindpalace_core::backup::backup_zip(&self.data) {
            Ok(x) => x,
            Err(e) => {
                self.show_toast(trf!("Sicherung fehlgeschlagen: {e:#}", "Backup failed: {e:#}"), crate::history::ToastKind::Plain, cx);
                return;
            }
        };
        let downloads = dirs_downloads();
        let rx = cx.prompt_for_new_path(&downloads, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            let res = std::fs::write(&path, &bytes);
            this.update(cx, |this, cx| {
                let msg = match res {
                    Ok(()) => trf!("Sicherung gespeichert: {}", "Backup saved: {}", path.display()),
                    Err(e) => trf!("Sicherung fehlgeschlagen: {e}", "Backup failed: {e}"),
                };
                this.show_toast(msg, crate::history::ToastKind::Plain, cx);
            })
            .ok();
        })
        .detach();
    }
}

fn dirs_downloads() -> std::path::PathBuf {
    std::env::var("USERPROFILE").map(|h| std::path::PathBuf::from(h).join("Downloads")).unwrap_or_else(|_| std::env::temp_dir())
}
