//! The setup window (`Mindpalace.exe --setup …`). Mindpalace-Setup-x.y.z.exe unpacks the app into a temporary
//! folder and runs it in this mode, so the installer looks like the app because it is the app: same renderer, fonts
//! and colours. The installation itself is the NSIS script, started silently from here (see `install`).
//!
//! Design work without an installer: `cargo run -p mindpalace -- --setup` plays an installation in debug builds.

mod field;
mod install;

pub use install::{Args, args};

use crate::theme::{ActiveTokens as _, Tokens};
use crate::ui::*;
use field::{Field, Mood};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use install::{Existing, Outcome, Progress};
use mindpalace_core::i18n::{self, Lang};
use mindpalace_core::settings::Settings;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const WIDTH: f32 = 720.;
const HEIGHT: f32 = 556.;
const HERO: f32 = 312.;
const GUTTER: f32 = 44.;

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    /// The language of the setup and the app; skipped when an earlier install has already asked.
    Language,
    Ready,
    Installing,
    Done,
    Failed(String),
}

struct Setup {
    args: Args,
    existing: Option<Existing>,
    dir: PathBuf,
    desktop: bool,
    phase: Phase,
    /// The installer's progress, at most a bar length per second, so a fast disk does not make it jump.
    target: f32,
    /// `target` eased like the dot strip eases it: number, bar and picture say the same.
    shown: f32,
    step: &'static str,
    field: Rc<RefCell<Field>>,
    focus: FocusHandle,
}

/// Opens the setup window in an initialised app.
pub fn open(args: Args, cx: &mut App) {
    // the bar is a dot strip, whatever the app itself is set to
    crate::dotscope::set_enabled(true);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(WIDTH), px(HEIGHT)), cx)),
        titlebar: Some(TitlebarOptions { title: Some("Mindpalace Setup".into()), appears_transparent: true, traffic_light_position: None }),
        is_resizable: false,
        ..Default::default()
    };
    let opened = gpui_kit::open_window(opts, cx, move |window, cx| {
        let view = cx.new(|cx| Setup::new(args, cx));
        let weak = view.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let busy = weak.read_with(cx, |s, _| s.phase == Phase::Installing).unwrap_or(false);
            if !busy {
                cx.quit();
            }
            !busy
        });
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
        window.activate_window();
        view
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(_) => install::mark_opened(),
        Err(_) => cx.update(|cx| cx.quit()),
    })
    .detach();
}

impl Setup {
    fn new(args: Args, cx: &mut Context<Self>) -> Self {
        let existing = install::existing(&args.guid);
        Self {
            dir: existing.as_ref().map_or_else(|| args.dir.clone(), |e| e.dir.clone()),
            desktop: existing.is_none() || install::has_desktop_shortcut(),
            existing,
            args,
            phase: if Lang::parse(Settings::load().str_value("/language")).is_some() { Phase::Ready } else { Phase::Language },
            target: 0.,
            shown: 0.,
            step: "",
            field: Field::new(),
            focus: cx.focus_handle(),
        }
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        match self.phase {
            Phase::Language => {
                self.phase = Phase::Ready;
                cx.notify();
            }
            Phase::Ready => self.install(cx),
            // back to the options: the folder may be what went wrong
            Phase::Failed(_) => {
                self.phase = Phase::Ready;
                self.field.borrow_mut().set(Mood::Idle);
                cx.notify();
            }
            Phase::Done => self.launch(cx),
            Phase::Installing => {}
        }
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        let state = install::start(&self.args, self.dir.clone(), self.desktop);
        self.phase = Phase::Installing;
        self.target = 0.;
        self.shown = 0.;
        self.step = install::preparing();
        self.field.borrow_mut().set(Mood::Filling(0.));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let dt = std::mem::replace(&mut last, Instant::now()).elapsed().as_secs_f32();
                match this.update(cx, |this, cx| this.follow(&state, dt, cx)) {
                    Ok(true) => {}
                    _ => break,
                }
            }
        })
        .detach();
    }

    /// Takes over the installer's progress; false once it is over. "Done" waits for the bar to arrive.
    fn follow(&mut self, state: &Arc<Mutex<Progress>>, dt: f32, cx: &mut Context<Self>) -> bool {
        let Ok(p) = state.lock().map(|p| p.clone()) else { return false };
        self.step = p.step;
        self.target = p.frac.min(self.target + dt);
        self.shown += (self.target - self.shown) * (1. - (-dt / 0.22).exp());
        if self.target - self.shown < 0.004 {
            self.shown = self.target;
        }
        let (phase, mood) = match p.outcome {
            Outcome::Failed(e) => (Phase::Failed(e), Mood::Failed),
            Outcome::Done if self.shown >= 1. => (Phase::Done, Mood::Done),
            _ => (Phase::Installing, Mood::Filling(self.shown)),
        };
        if phase == Phase::Done && self.args.installer.is_some() {
            save_language();
        }
        self.phase = phase;
        self.field.borrow_mut().set(mood);
        cx.notify();
        self.phase == Phase::Installing
    }

    fn launch(&mut self, cx: &mut Context<Self>) {
        if self.args.installer.is_none() {
            return cx.quit(); // demo
        }
        match install::launch(&self.dir) {
            Ok(()) => cx.quit(),
            Err(e) => {
                self.phase = Phase::Failed(trf!("Mindpalace ließ sich nicht starten: {e}", "Mindpalace couldn't be started: {e}"));
                self.field.borrow_mut().set(Mood::Failed);
                cx.notify();
            }
        }
    }

    fn pick_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(tr!("Ordner wählen", "Choose folder").into()) });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| {
                    this.dir = install::app_folder(&p);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Heading, the line below it and the main button for the phase.
    fn words(&self) -> (&'static str, String, &'static str) {
        let old = self.existing.as_ref().map(|e| e.version.as_deref().unwrap_or(tr!("einer älteren Version", "an older version")));
        match (&self.phase, old) {
            (Phase::Language, _) => (tr!("Sprache wählen", "Choose your language"), tr!("Für die Einrichtung und die App. In den Einstellungen jederzeit änderbar.", "For this setup and the app. You can change it in Settings at any time.").into(), tr!("Weiter", "Continue")),
            (Phase::Ready, None) => (
                tr!("Mindpalace installieren", "Install Mindpalace"),
                tr!("Gedanken und Aufgaben schnell erfassen. Alles bleibt auf deinem Rechner.", "Capture thoughts and tasks in seconds. Everything stays on your computer.").into(),
                tr!("Installieren", "Install"),
            ),
            (Phase::Ready, Some(v)) if v == VERSION => (
                tr!("Mindpalace neu installieren", "Reinstall Mindpalace"),
                tr!("Diese Version ist schon da. Deine Einträge und Einstellungen bleiben erhalten.", "You already have this version. Your entries and settings will be kept.").into(),
                tr!("Neu installieren", "Reinstall"),
            ),
            (Phase::Ready, Some(v)) => (
                tr!("Mindpalace aktualisieren", "Update Mindpalace"),
                trf!("Von {v} auf {VERSION}. Deine Einträge und Einstellungen bleiben erhalten.", "From {v} to {VERSION}. Your entries and settings will be kept."),
                tr!("Aktualisieren", "Update"),
            ),
            (Phase::Installing, _) => (tr!("Wird installiert", "Installing"), self.step.into(), ""),
            (Phase::Done, _) => (tr!("Mindpalace ist bereit", "Mindpalace is ready"), tr!("Du findest es auch im Startmenü.", "You'll also find it in the Start menu.").into(), tr!("Mindpalace öffnen", "Open Mindpalace")),
            (Phase::Failed(e), _) => (tr!("Das hat nicht geklappt", "That didn't work"), e.clone(), tr!("Zurück", "Back")),
        }
    }

    /// The whole window follows the choice at once.
    fn choose(&mut self, lang: Lang, cx: &mut Context<Self>) {
        i18n::set_lang(lang);
        cx.notify();
    }

    fn languages(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hover = a(t.foreground, 0.28);
        div().flex().gap_3().children([Lang::De, Lang::En].map(|l| {
            let on = i18n::lang() == l;
            plate(t)
                .id(l.code())
                .flex()
                .flex_1()
                .h(px(54.))
                .items_center()
                .gap_3()
                .px_4()
                .cursor_pointer()
                .map(|d| if on { d.border_color(a(t.foreground, 0.75)) } else { d.hover(move |s| s.border_color(hover)) })
                .child(div().mono().t_px(12., 16.).text_color(t.faint).child(l.code().to_uppercase()))
                .child(div().flex_1().t_sm().medium().text_color(if on { t.foreground } else { t.muted_foreground }).child(l.name()))
                .when(on, |d| d.child(lucide("check").size_4().text_color(t.foreground)))
                .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                    s.choose(l, cx);
                    if e.click_count() > 1 {
                        s.go(cx);
                    }
                }))
        }))
    }

    fn options(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let fixed = self.existing.is_some();
        let fg = t.foreground;
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(
                plate(t)
                    .flex()
                    .h(px(42.))
                    .items_center()
                    .gap_2p5()
                    .pl_3()
                    .pr(px(6.))
                    .child(lucide("folder").size_4().text_color(t.muted_foreground))
                    .child(div().min_w_0().flex_1().truncate().mono().t_px(12.5, 17.).text_color(t.muted_foreground).child(self.dir.display().to_string()))
                    .when(!fixed, |d| d.child(button("dir", BtnVariant::GhostMuted, BtnSize::Sm, cx).child(tr!("Ändern", "Change")).on_click(cx.listener(|s, _, _, cx| s.pick_dir(cx))))),
            )
            .child(
                div().flex().child(
                    div()
                        .id("desktop")
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .pl(px(2.))
                        .cursor_pointer()
                        .t_sm()
                        .text_color(t.muted_foreground)
                        .hover(move |s| s.text_color(fg))
                        .child(checkbox_anim(self.desktop, false, 1., "setup-desktop", cx))
                        .child(tr!("Verknüpfung auf dem Desktop", "Desktop shortcut"))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.desktop = !s.desktop;
                            note_toggle("setup-desktop");
                            cx.notify();
                        })),
                ),
            )
    }

    fn progress(&self, t: &Tokens) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_4()
            .child(div().min_w_0().flex_1().child(crate::dotscope::strip("setup", self.target, 4, 5., t)))
            .child(div().w(px(44.)).flex().justify_end().mono().t_px(13., 18.).text_color(t.muted_foreground).child(trf!("{} %", "{}%", (self.shown * 100.).round() as u32)))
    }
}

/// The app starts in the language chosen here. Everything else in an existing settings.json stays.
fn save_language() {
    let mut s = Settings::load();
    if s.str_value("/language") != i18n::lang().code() {
        s.set("/language", serde_json::json!(i18n::lang().code()));
        if let Err(e) = s.save() {
            eprintln!("[setup] language not saved: {e:#}");
        }
    }
}

/// Minimise and close, like the main window's (workspace::window_controls); this window has no maximise.
fn caption(id: &'static str, glyph: char, area: WindowControlArea, t: &Tokens) -> impl IntoElement {
    let close = area == WindowControlArea::Close;
    div()
        .id(id)
        .flex()
        .h_full()
        .w(px(46.))
        .occlude()
        .items_center()
        .justify_center()
        .font_family("Segoe Fluent Icons")
        .text_size(px(10.))
        .text_color(a(t.foreground, 0.85))
        .window_control_area(area)
        .hover(move |s| if close { s.bg(rgb(0xc42b1c)).text_color(white()) } else { s.bg(hsla(0., 0., 0.5, 0.18)) })
        .child(glyph.to_string())
}

impl Render for Setup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.tokens().clone();
        let busy = self.phase == Phase::Installing;
        let (title, line, action) = self.words();
        let (key, body) = match self.phase {
            Phase::Language => ("language", Some(self.languages(&t, cx).into_any_element())),
            Phase::Ready => ("ready", Some(self.options(&t, cx).into_any_element())),
            Phase::Installing => ("installing", Some(self.progress(&t).into_any_element())),
            Phase::Done => ("done", None),
            Phase::Failed(_) => ("failed", None),
        };
        let content = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_size(px(27.)).line_height(px(34.)).semibold().child(tracked(title, px(-0.6))))
                    .child(div().t_sm().text_color(t.muted_foreground).child(line)),
            )
            .children(body);
        div()
            .id("setup")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, _, cx| match e.keystroke.key.as_str() {
                "enter" => s.go(cx),
                "left" | "up" if s.phase == Phase::Language => s.choose(Lang::De, cx),
                "right" | "down" if s.phase == Phase::Language => s.choose(Lang::En, cx),
                "escape" if s.phase != Phase::Installing => cx.quit(),
                _ => {}
            }))
            .relative()
            .size_full()
            .bg(t.background)
            .text_color(t.foreground)
            .child(div().absolute().top_0().left_0().w_full().h(px(HERO)).child(field::view(self.field.clone(), &t)))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .flex()
                    .justify_end()
                    .w_full()
                    .h(px(40.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(caption("win-min", '\u{E921}', WindowControlArea::Min, &t))
                    // an installation is not interrupted halfway: no close button, but its place stays
                    .map(|d| if busy { d.child(div().w(px(46.))) } else { d.child(caption("win-close", '\u{E8BB}', WindowControlArea::Close, &t)) }),
            )
            .child(div().absolute().top(px(HERO)).left_0().w_full().px(px(GUTTER)).child(enter(content, key, 420, 10.)))
            .child(
                div()
                    .absolute()
                    .bottom(px(28.))
                    .left_0()
                    .flex()
                    .w_full()
                    .h_8()
                    .items_center()
                    .gap_2()
                    .px(px(GUTTER))
                    .child(div().flex_1().mono().t_px(12., 16.).text_color(t.faint).child(VERSION))
                    // the way back to the language
                    .when(self.phase == Phase::Ready, |d| {
                        d.child(button("lang", BtnVariant::GhostMuted, BtnSize::Default, cx).child(lucide("languages")).child(i18n::lang().name()).on_click(cx.listener(|s, _, _, cx| {
                            s.phase = Phase::Language;
                            cx.notify();
                        })))
                    })
                    .when(matches!(self.phase, Phase::Done | Phase::Failed(_)), |d| d.child(button("close", BtnVariant::GhostMuted, BtnSize::Default, cx).child(tr!("Schließen", "Close")).on_click(|_, _, cx| cx.quit())))
                    .when(!busy, |d| d.child(button("go", BtnVariant::Primary, BtnSize::Default, cx).px_4().child(action).on_click(cx.listener(|s, _, _, cx| s.go(cx))))),
            )
    }
}
