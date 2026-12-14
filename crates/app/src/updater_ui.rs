//! App updates (electron/updater.ts port): check GitHub Releases 10 s after start and every 4 h (if enabled),
//! download on request with SHA-512 check, then "Neu starten und installieren" runs the installer silently
//! and quits. State lives in a global so the settings page and anything else can show it.

use gpui_kit::*;
use mindpalace_core::settings::Settings;
use mindpalace_core::updater::{self, Update};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const CHECK_DELAY: Duration = Duration::from_secs(10);
const CHECK_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);

#[derive(Clone, Debug)]
pub enum UpdateState {
    Disabled(String),
    Idle,
    Checking,
    UpToDate { checked_at: i64 },
    Available(Update),
    Downloading { version: String, percent: u8 },
    Ready { version: String, path: PathBuf, notes: Option<String> },
    Error(String),
}

pub struct Updater {
    pub state: UpdateState,
}

impl Global for Updater {}

/// Updates work only in release builds (installed app); `MINDPALACE_UPDATER_TEST=1` enables them in dev.
fn enabled() -> bool {
    !cfg!(debug_assertions) || std::env::var("MINDPALACE_UPDATER_TEST").is_ok_and(|v| v == "1")
}

fn set(cx: &mut App, s: UpdateState) {
    cx.update_global::<Updater, _>(|u, _| u.state = s);
    cx.refresh_windows();
}

pub fn state(cx: &App) -> UpdateState {
    cx.try_global::<Updater>().map(|u| u.state.clone()).unwrap_or(UpdateState::Idle)
}

fn busy(cx: &App) -> bool {
    matches!(state(cx), UpdateState::Checking | UpdateState::Downloading { .. } | UpdateState::Ready { .. })
}

/// Called once at startup: installs the global and schedules the automatic checks.
pub fn init(cx: &mut App) {
    if !enabled() {
        cx.set_global(Updater { state: UpdateState::Disabled(tr!("Automatische Updates sind in Entwicklungs-Builds nicht verfügbar.", "Automatic updates are not available in development builds.").into()) });
        return;
    }
    cx.set_global(Updater { state: UpdateState::Idle });
    cx.spawn(async move |cx: &mut AsyncApp| {
        cx.background_executor().timer(CHECK_DELAY).await;
        loop {
            if Settings::load().auto_check_updates() {
                cx.update(|cx| check_now(cx));
            }
            cx.background_executor().timer(CHECK_INTERVAL).await;
        }
    })
    .detach();
}

pub fn check_now(cx: &mut App) {
    if !enabled() || busy(cx) {
        return;
    }
    set(cx, UpdateState::Checking);
    let beta = Settings::load().update_channel() == "beta";
    cx.spawn(async move |cx: &mut AsyncApp| {
        let res = cx.background_executor().spawn(async move { updater::check(env!("CARGO_PKG_VERSION"), beta) }).await;
        cx.update(|cx| {
            set(
                cx,
                match res {
                    Ok(Some(u)) => UpdateState::Available(u),
                    Ok(None) => UpdateState::UpToDate { checked_at: mindpalace_core::time::now_ms() },
                    Err(e) => UpdateState::Error(e),
                },
            )
        });
    })
    .detach();
}

pub fn download(cx: &mut App) {
    let UpdateState::Available(u) = state(cx) else { return };
    let version = u.version.clone();
    set(cx, UpdateState::Downloading { version: version.clone(), percent: 0 });
    let done = Arc::new(AtomicU64::new(0));
    let total = Arc::new(AtomicU64::new(u.size.unwrap_or(0)));
    let (d2, t2) = (done.clone(), total.clone());
    let notes = u.notes.clone();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let job = cx.background_executor().spawn(async move {
            updater::download(&u, &updater::cache_dir(), |d, t| {
                d2.store(d, Ordering::Relaxed);
                if let Some(t) = t {
                    t2.store(t, Ordering::Relaxed);
                }
            })
        });
        // progress while the download runs
        let mut job = std::pin::pin!(job);
        let res = loop {
            let tick = cx.background_executor().timer(Duration::from_millis(250));
            match futures_select(&mut job, tick).await {
                Some(r) => break r,
                None => {
                    let (d, t) = (done.load(Ordering::Relaxed), total.load(Ordering::Relaxed));
                    let percent = if t > 0 { ((d * 100) / t).min(100) as u8 } else { 0 };
                    let v = version.clone();
                    cx.update(|cx| set(cx, UpdateState::Downloading { version: v, percent }));
                }
            }
        };
        cx.update(|cx| {
            set(
                cx,
                match res {
                    Ok(path) => UpdateState::Ready { version: version.clone(), path, notes },
                    Err(e) => UpdateState::Error(e),
                },
            )
        });
    })
    .detach();
}

/// Waits for whichever finishes first: the job (Some) or the tick (None).
async fn futures_select<F: std::future::Future + Unpin, T: std::future::Future>(job: &mut F, tick: T) -> Option<F::Output> {
    use std::task::Poll;
    let mut tick = std::pin::pin!(tick);
    std::future::poll_fn(|cx| {
        if let Poll::Ready(r) = std::pin::Pin::new(&mut *job).poll(cx) {
            return Poll::Ready(Some(r));
        }
        if tick.as_mut().poll(cx).is_ready() {
            return Poll::Ready(None);
        }
        Poll::Pending
    })
    .await
}

/// "Neu starten und installieren".
pub fn install(cx: &mut App) {
    let UpdateState::Ready { path, .. } = state(cx) else { return };
    match updater::launch_installer(&path) {
        Ok(()) => cx.quit(),
        Err(e) => set(cx, UpdateState::Error(e)),
    }
}

/// The status line of Settings › Über & Updates.
/// The Hex header of "Über & Updates": the mark, the tracked wordmark, the version in mono and the update state as a
/// lit dot (up to date), a dim dot (idle / off), the dot loader (checking) or a dot meter (downloading).
pub fn about_plate(logo: std::sync::Arc<Image>, cx: &App) -> gpui_kit::AnyElement {
    use crate::theme::ActiveTokens as _;
    use crate::ui::*;
    use gpui_kit::prelude::FluentBuilder as _;
    let t = cx.tokens().clone();
    let st = state(cx);
    let (dot_on, label): (bool, String) = match &st {
        UpdateState::UpToDate { .. } => (true, tr!("Aktuell", "Up to date").into()),
        UpdateState::Available(u) => (true, trf!("{} verfügbar", "{} available", u.version)),
        UpdateState::Ready { version, .. } => (true, trf!("{version} bereit", "{version} ready")),
        UpdateState::Downloading { percent, .. } => (true, trf!("Lädt {percent}%", "Downloading {percent}%")),
        UpdateState::Checking => (false, tr!("Prüft …", "Checking …").into()),
        UpdateState::Error(_) => (false, tr!("Fehler", "Error").into()),
        UpdateState::Disabled(_) => (false, tr!("Updates aus", "Updates off").into()),
        UpdateState::Idle => (false, tr!("Nicht geprüft", "Not checked").into()),
    };
    let status = div()
        .flex()
        .items_center()
        .gap_2()
        .mono()
        .t_px(12., 16.)
        .text_color(if dot_on { t.foreground } else { t.faint })
        .map(|d| if matches!(st, UpdateState::Checking) { d.child(dot_loader("upd-check", 3., &t)) } else { d.child(lit_dot(dot_on, 6., &t)) })
        .child(label.to_uppercase());
    plate(&t)
        .flex()
        .flex_col()
        .gap_4()
        .p_5()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(img(logo).size(px(22.)).flex_shrink_0())
                .child(div().flex().flex_col().gap_1().child(tracked("MINDPALACE", px(2.)).t_px(13., 16.).font_weight(FontWeight(640.))).child(div().mono().t_px(12., 16.).text_color(t.faint).child(format!("v{} · Windows", env!("CARGO_PKG_VERSION")))))
                .child(div().ml_auto().child(status)),
        )
        .when_some(match &st { UpdateState::Downloading { percent, .. } => Some(*percent), _ => None }, |d, p| {
            d.child(crate::dotscope::strip("upd-progress", p as f32 / 100., 2, 4.0, &t))
        })
        .into_any_element()
}

pub fn status_text(cx: &App) -> String {
    match state(cx) {
        UpdateState::Disabled(r) => r,
        UpdateState::Idle => tr!("Noch nicht geprüft", "Not checked yet").into(),
        UpdateState::Checking => tr!("Suche nach Updates …", "Checking for updates …").into(),
        UpdateState::UpToDate { checked_at } => trf!("Aktuell, geprüft {}", "Up to date, checked {}", mindpalace_core::time::format_date_time(checked_at)),
        UpdateState::Available(u) => trf!("Version {} ist verfügbar.", "Version {} is available.", u.version),
        UpdateState::Downloading { version, percent } => trf!("Lade Version {version} … {percent} %", "Downloading version {version} … {percent}%"),
        UpdateState::Ready { version, .. } => trf!("Version {version} ist bereit zur Installation.", "Version {version} is ready to install."),
        UpdateState::Error(e) => trf!("Fehler: {e}", "Error: {e}"),
    }
}

/// Release notes of an available or downloaded update.
pub fn notes(cx: &App) -> Option<String> {
    match state(cx) {
        UpdateState::Available(u) => u.notes,
        UpdateState::Ready { notes, .. } => notes,
        _ => None,
    }
}

/// (button label, action) for the current state; None = no button (disabled builds, while busy).
pub fn action(cx: &App) -> Option<(&'static str, fn(&mut App))> {
    match state(cx) {
        UpdateState::Disabled(_) | UpdateState::Checking | UpdateState::Downloading { .. } => None,
        UpdateState::Available(_) => Some((tr!("Herunterladen", "Download"), download)),
        UpdateState::Ready { .. } => Some((tr!("Neu starten und installieren", "Restart and install"), install)),
        UpdateState::Idle | UpdateState::UpToDate { .. } | UpdateState::Error(_) => Some((tr!("Nach Updates suchen", "Check for updates"), check_now)),
    }
}
