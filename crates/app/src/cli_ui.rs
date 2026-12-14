//! Installing / updating the managed Claude Code and Codex CLIs from the app (lib/providers.ts installCli):
//! a background install with progress, the "Installieren" / "Aktualisieren" control, and the silent update of
//! managed CLIs at startup (cliManager.ts autoUpdateManaged).

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::cli_manager::{self, Phase, Progress};
use mindpalace_core::provider_status::tools_dir;
use std::sync::{Arc, Mutex};
use std::time::Duration;

impl Workspace {
    /// Downloads, verifies and activates the latest `id` CLI in the background; progress lands in `cli_install`.
    pub fn install_cli(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.cli_install.get(id).is_some_and(Progress::busy) {
            return;
        }
        let id = id.to_string();
        let shared: Arc<Mutex<Option<Progress>>> = Arc::new(Mutex::new(None));
        self.cli_install.insert(id.clone(), Progress { id: id.clone(), phase: Phase::Resolving, percent: 0, version: None, message: None });
        cx.notify();
        let sink = shared.clone();
        let job_id = id.clone();
        let job = cx.background_spawn(async move {
            cli_manager::install_cli(&tools_dir(), &job_id, &mut |p| {
                *sink.lock().unwrap() = Some(p);
            })
        });
        cx.spawn(async move |this, cx| {
            // mirror the background progress into the UI until the job ends
            let mut job = std::pin::pin!(job);
            loop {
                let tick = cx.background_executor().timer(Duration::from_millis(250));
                let done = futures_lite_select(&mut job, tick).await;
                let latest = shared.lock().unwrap().clone();
                let finished = done.is_some();
                let ok = this
                    .update(cx, |this, cx| {
                        if let Some(p) = latest {
                            this.cli_install.insert(p.id.clone(), p);
                        }
                        if let Some(result) = &done {
                            let p = match result {
                                Ok(v) => Progress { id: id.clone(), phase: Phase::Done, percent: 100, version: Some(v.clone()), message: this.cli_install.get(&id).and_then(|p| p.message.clone()) },
                                Err(e) => Progress { id: id.clone(), phase: Phase::Error, percent: 0, version: None, message: Some(e.clone()) },
                            };
                            this.cli_install.insert(id.clone(), p);
                            this.refresh_provider_status(cx);
                        }
                        cx.notify();
                    })
                    .is_ok();
                if finished || !ok {
                    break;
                }
            }
        })
        .detach();
    }

    /// cliManager.ts autoUpdateManaged: silently updates CLIs Mindpalace installed itself.
    pub fn auto_update_clis(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        cx.spawn(async move |this, cx| {
            let updated = cx
                .background_spawn(async move {
                    let mut any = false;
                    cli_manager::auto_update_managed(&settings, &tools_dir(), &mut |p| any |= p.phase == Phase::Done);
                    any
                })
                .await;
            if updated {
                this.update(cx, |this, cx| this.refresh_provider_status(cx)).ok();
            }
        })
        .detach();
    }

    /// "Installieren" (not installed) / "Aktualisieren" (managed and outdated) with the running progress.
    /// None for the local provider or when nothing is to do.
    pub fn cli_install_control(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        if id == "local" {
            return None;
        }
        let t = cx.tokens().clone();
        let st = self.provider_status.iter().find(|s| s.id == id);
        let progress = self.cli_install.get(id);
        if let Some(p) = progress.filter(|p| p.busy() || p.phase == Phase::Error) {
            let busy = p.busy();
            let id_s = id.to_string();
            return Some(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .mono()
                    .t_px(12., 16.)
                    .text_color(if busy { t.muted_foreground } else { t.destructive_foreground })
                    .when(busy, |d| {
                        if p.phase == Phase::Downloading {
                            // download: a short one-row dot meter
                            d.child(div().w(rems(4.)).flex_shrink_0().child(crate::dotscope::strip(format!("cli-dl-{id}"), p.percent as f32 / 100., 1, 3.2, &t)))
                        } else {
                            d.child(crate::ui::dot_loader(SharedString::from(format!("cli-busy-{id}")), 2.5, &t))
                        }
                    })
                    .child(div().min_w_0().truncate().child(p.label()))
                    .when(!busy, |d| {
                        d.child(
                            button(SharedString::from(format!("cli-retry-{id}")), BtnVariant::Outline, BtnSize::Xs, cx)
                                .child(tr!("Erneut versuchen", "Try again"))
                                .on_click(cx.listener(move |ws, _, _, cx| ws.install_cli(&id_s, cx))),
                        )
                    })
                    .into_any_element(),
            );
        }
        let st = st?;
        // a pinned custom binary is the user's business; a managed install takes precedence over a PATH one
        let managed = !matches!(st.source, Some(mindpalace_core::provider_status::BinarySource::Custom));
        let (icon, label) = if !st.installed {
            ("download", tr!("Installieren", "Install").to_string())
        } else if st.update_available && managed {
            ("circle-arrow-up", st.latest_version.as_deref().map(|v| trf!("Auf {v} aktualisieren", "Update to {v}")).unwrap_or_else(|| tr!("Aktualisieren", "Update").into()))
        } else {
            return None;
        };
        let id_s = id.to_string();
        Some(
            button(SharedString::from(format!("cli-install-{id}")), BtnVariant::Outline, BtnSize::Xs, cx)
                .child(lucide(icon).size_3p5())
                .child(label)
                .on_click(cx.listener(move |ws, _, _, cx| ws.install_cli(&id_s, cx)))
                .into_any_element(),
        )
    }
}

/// Waits for `job` or `tick`, whichever comes first; Some(result) when the job finished.
async fn futures_lite_select<T: 'static>(job: &mut std::pin::Pin<&mut Task<T>>, tick: Task<()>) -> Option<T> {
    use std::future::Future;
    use std::task::Poll;
    let mut tick = std::pin::pin!(tick);
    std::future::poll_fn(|cx| {
        if let Poll::Ready(v) = job.as_mut().poll(cx) {
            return Poll::Ready(Some(v));
        }
        if tick.as_mut().poll(cx).is_ready() {
            return Poll::Ready(None);
        }
        Poll::Pending
    })
    .await
}
