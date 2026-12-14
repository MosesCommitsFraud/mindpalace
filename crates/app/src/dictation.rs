//! Dictation in the window (src/renderer/lib/dictation.ts, DictationControl.tsx): mic buttons in the note and chat
//! composers, hold-to-talk, Hex's Dot scope bubble on the real microphone level, transcription in the background
//! and the text inserted at the caret. Model downloads and the "Testen" check for Settings › Diktieren.

use crate::dotscope::LiveScope;
use crate::history::ToastKind;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_dictation::models::{self, ModelProgress, ProgressState};
use mindpalace_dictation::{Engine, MAX_MS, MIN_MS, Recorder, text};
use mindpalace_dotscope::sim::Stage;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Which composer started the recording; the text goes there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Owner {
    Composer,
    Chat,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Idle,
    /// The mic is opening (shown like recording: the user wants no grey phase).
    Starting,
    Recording,
    Transcribing,
}

pub const HOLD_KEYS: [&str; 5] = ["Ctrl+Space", "Ctrl+Shift+Space", "F8", "F9", ""];

pub struct DictationUi {
    pub phase: Phase,
    pub owner: Option<Owner>,
    pub started: Instant,
    recorder: Option<Recorder>,
    /// bumped by every start / cancel, so a late mic open of a cancelled recording is dropped
    token: u64,
    pub live: Arc<LiveScope>,
    /// The bubble stays a moment after the end so Hex's plate can collapse.
    pub bubble_until: Option<Instant>,
    pub engine: Arc<Mutex<Engine>>,
    /// Running or finished downloads (progress, cancel flag).
    pub downloads: HashMap<String, (ModelProgress, Arc<AtomicBool>)>,
    pub testing: bool,
    pub test_result: Option<Result<String, String>>,
    pub show_all: bool,
    /// Hold-to-talk: the key is down and started this recording.
    holding: bool,
    pressed_at: Instant,
    pub server_url: Entity<InputState>,
    pub server_model: Entity<InputState>,
    pub server_key: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl DictationUi {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let s = mindpalace_core::settings::Settings::load();
        let field = |value: &str, placeholder: &str, window: &mut Window, cx: &mut Context<Workspace>| {
            let value = value.to_string();
            let placeholder = placeholder.to_string();
            let e = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            e.update(cx, |st, cx| st.set_value(value, window, cx));
            e
        };
        let server_url = field(s.dictation_server_url(), "http://talos:8000/v1", window, cx);
        let server_model = field(s.str_value("/dictation/serverModel"), "cohere-transcribe", window, cx);
        let server_key = field(s.dictation_server_api_key(), "optional", window, cx);
        let mut subs = vec![];
        for (input, ptr) in [(&server_url, "/dictation/serverUrl"), (&server_model, "/dictation/serverModel"), (&server_key, "/dictation/serverApiKey")] {
            subs.push(cx.subscribe_in(input, window, move |ws, input, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    let v = input.read(cx).value().trim().to_string();
                    if ws.settings.str_value(ptr) != v {
                        ws.set_setting(ptr, serde_json::json!(v), cx);
                    }
                }
            }));
        }
        // Electron: the default model is fetched once in the background, the audio stack warmed up
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            mindpalace_dictation::warm_up();
            cx.background_executor().timer(Duration::from_secs(5)).await;
            this.update(cx, |ws, cx| ws.auto_download_model(cx)).ok();
        })
        .detach();
        Self {
            phase: Phase::Idle,
            owner: None,
            started: Instant::now(),
            recorder: None,
            token: 0,
            live: Arc::new(LiveScope::default()),
            bubble_until: None,
            engine: Arc::new(Mutex::new(Engine::default())),
            downloads: HashMap::new(),
            testing: false,
            test_result: None,
            show_all: false,
            holding: false,
            pressed_at: Instant::now(),
            server_url,
            server_model,
            server_key,
            _subs: subs,
        }
    }

    /// Recording (or opening the mic) for `owner`.
    pub fn active_for(&self, owner: Owner) -> bool {
        self.owner == Some(owner) && matches!(self.phase, Phase::Starting | Phase::Recording)
    }
}

impl Workspace {
    fn composer_of(&self, owner: Owner) -> Entity<TextareaState> {
        match owner {
            Owner::Composer => self.composer.clone(),
            Owner::Chat => self.chat_composer.clone(),
        }
    }

    /// Mic button: click starts, click again stops.
    pub fn toggle_dictation(&mut self, owner: Owner, window: &mut Window, cx: &mut Context<Self>) {
        match self.dictation.phase {
            Phase::Idle => self.start_dictation(owner, window, cx),
            Phase::Starting | Phase::Recording if self.dictation.owner == Some(owner) => self.stop_dictation(window, cx),
            _ => {}
        }
    }

    pub fn start_dictation(&mut self, owner: Owner, window: &mut Window, cx: &mut Context<Self>) {
        if self.dictation.phase != Phase::Idle {
            return;
        }
        let engine = self.settings.dictation_engine().to_string();
        if engine == "off" {
            self.show_toast(tr!("Diktieren ist in den Einstellungen ausgeschaltet.", "Dictation is turned off in Settings."), ToastKind::Plain, cx);
            return;
        }
        let d = &mut self.dictation;
        d.token += 1;
        let token = d.token;
        d.phase = Phase::Starting;
        d.owner = Some(owner);
        d.started = Instant::now();
        d.live.restart();
        d.bubble_until = None;
        // local engine: load the model while the user speaks
        if engine == "local" {
            let eng = d.engine.clone();
            let id = models::model_or_default(self.settings.dictation_local_model()).id.clone();
            cx.background_spawn(async move {
                let _ = eng.lock().unwrap().prepare(&id);
            })
            .detach();
        }
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            // MINDPALACE_DICTATION_MIC: input device by name (tests; the app otherwise uses the system default like Electron)
            let opened = cx.background_spawn(async move { Recorder::start(std::env::var("MINDPALACE_DICTATION_MIC").ok().as_deref()) }).await;
            let ok = this
                .update_in(cx, |ws, window, cx| {
                    if ws.dictation.token != token {
                        return false; // cancelled meanwhile: dropping the recorder closes the mic
                    }
                    match opened {
                        Ok(rec) => {
                            ws.dictation.recorder = Some(rec);
                            ws.dictation.phase = Phase::Recording;
                            cx.notify();
                            true
                        }
                        Err(e) => {
                            ws.reset_dictation(cx);
                            ws.show_toast(e, ToastKind::Plain, cx);
                            let _ = window;
                            false
                        }
                    }
                })
                .unwrap_or(false);
            if !ok {
                return;
            }
            // pump the mic level into the bubble; stop by itself after MAX_MS
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                let go_on = this
                    .update_in(cx, |ws, window, cx| {
                        let d = &ws.dictation;
                        if d.token != token || d.phase != Phase::Recording {
                            return false;
                        }
                        if let Some(r) = &d.recorder {
                            d.live.set_loudness(r.loudness());
                        }
                        if d.started.elapsed() >= Duration::from_millis(MAX_MS) {
                            ws.stop_dictation(window, cx);
                            return false;
                        }
                        // the footer timer
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !go_on {
                    break;
                }
            }
        })
        .detach();
    }

    fn reset_dictation(&mut self, cx: &mut Context<Self>) {
        let d = &mut self.dictation;
        d.phase = Phase::Idle;
        d.owner = None;
        d.recorder = None;
        d.holding = false;
        cx.notify();
    }

    /// Ends the bubble with Hex's collapse (Done or Failed) and hides it afterwards.
    fn end_bubble(&mut self, failed: bool, cx: &mut Context<Self>) {
        self.dictation.live.set_stage(if failed { Stage::Failed } else { Stage::Done });
        let until = Instant::now() + Duration::from_millis(900);
        self.dictation.bubble_until = Some(until);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(950)).await;
            this.update(cx, |ws, cx| {
                if ws.dictation.bubble_until.is_some_and(|u| u <= Instant::now()) {
                    ws.dictation.bubble_until = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Throws the recording away (Esc).
    pub fn cancel_dictation(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.dictation.phase, Phase::Starting | Phase::Recording) {
            return;
        }
        self.dictation.token += 1;
        self.reset_dictation(cx);
        self.end_bubble(true, cx);
    }

    /// Ends the recording and transcribes it; the text goes into the starter's composer.
    pub fn stop_dictation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.dictation;
        let long = d.started.elapsed() >= Duration::from_millis(MIN_MS);
        if d.phase == Phase::Starting {
            // the mic never opened: there is nothing to transcribe; say so instead of doing nothing
            self.cancel_dictation(cx);
            if long {
                self.show_toast(tr!("Das Mikrofon war noch nicht bereit. Bitte gleich nochmal versuchen.", "The microphone wasn't ready yet. Please try again in a moment."), ToastKind::Plain, cx);
            }
            return;
        }
        if d.phase != Phase::Recording {
            return;
        }
        let Some(rec) = d.recorder.take() else { return };
        let owner = d.owner.unwrap_or(Owner::Composer);
        d.holding = false;
        if !long {
            drop(rec);
            self.reset_dictation(cx);
            self.end_bubble(true, cx);
            return;
        }
        d.phase = Phase::Transcribing;
        d.live.set_stage(Stage::Processing);
        cx.notify();
        let s = &self.settings;
        let engine_kind = s.dictation_engine().to_string();
        let language = s.dictation_language().to_string();
        let model = models::model_or_default(s.dictation_local_model()).id.clone();
        let (url, server_model, key) = (s.dictation_server_url().to_string(), s.dictation_server_model().to_string(), s.dictation_server_api_key().to_string());
        let engine = d.engine.clone();
        let auto = s.dictation_auto_formulate();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let pcm = rec.stop();
                    // MINDPALACE_DICTATION_DUMP=<file.wav>: keep the last recording (debugging)
                    if let Some(p) = std::env::var_os("MINDPALACE_DICTATION_DUMP") {
                        let _ = std::fs::write(p, mindpalace_dictation::wav::encode_wav(&pcm, mindpalace_dictation::SAMPLE_RATE));
                    }
                    if engine_kind == "server" {
                        let wav = mindpalace_dictation::wav::encode_wav(&pcm, mindpalace_dictation::SAMPLE_RATE);
                        mindpalace_dictation::server::transcribe(&url, &server_model, &language, &key, &wav).map(|t| text::clean_text(&t))
                    } else {
                        engine.lock().unwrap().transcribe(&model, &language, &pcm)
                    }
                })
                .await;
            this.update_in(cx, |ws, window, cx| {
                ws.reset_dictation(cx);
                match result {
                    Ok(t) if t.is_empty() => {
                        ws.end_bubble(true, cx);
                        ws.show_toast(tr!("Nichts verstanden – etwas lauter oder näher ans Mikrofon?", "Didn't catch that. Try speaking louder or closer to the microphone."), ToastKind::Plain, cx);
                    }
                    Ok(t) => {
                        ws.end_bubble(false, cx);
                        ws.insert_dictated(owner, &t, window, cx);
                        if auto && owner == Owner::Composer {
                            ws.formulate(window, cx);
                        }
                    }
                    Err(e) => {
                        ws.end_bubble(true, cx);
                        ws.show_toast(e, ToastKind::Plain, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// Inserts the text at the caret of the owner's composer (dictationText.ts insertTranscript) and focuses it.
    pub fn insert_dictated(&mut self, owner: Owner, t: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.composer_of(owner);
        input.update(cx, |s, cx| {
            let value = s.value().to_string();
            let sel = s.selected_range();
            let (next, caret) = text::insert_transcript(&value, sel.start, sel.end, t);
            s.set_value(next, window, cx);
            s.set_selected_range(caret..caret, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    /// Hold-to-talk on the configured key (useHoldToTalk): hold → record, release → transcribe; a short tap
    /// toggles. Esc cancels. Returns true when the key was used.
    pub fn dictation_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let k = &ev.keystroke;
        let m = &k.modifiers;
        if k.key == "escape" && matches!(self.dictation.phase, Phase::Starting | Phase::Recording) {
            self.cancel_dictation(cx);
            return true;
        }
        let Some(spec) = text::parse_key_spec(self.settings.dictation_hold_key()) else { return false };
        if self.settings.dictation_engine() == "off" || !spec.matches(&k.key, m.control, m.alt, m.shift, m.platform) {
            return false;
        }
        if ev.is_held {
            return true;
        }
        let owner = if self.chat_open { Owner::Chat } else { Owner::Composer };
        match self.dictation.phase {
            Phase::Idle => {
                if self.settings_open || self.palette.is_some() {
                    return false;
                }
                self.dictation.pressed_at = Instant::now();
                self.start_dictation(owner, window, cx);
                self.dictation.holding = true;
            }
            Phase::Starting | Phase::Recording => self.stop_dictation(window, cx),
            Phase::Transcribing => {}
        }
        true
    }

    /// keyup of the main key, or a release of one of its modifiers, ends a hold (a short tap keeps recording).
    pub fn dictation_key_up(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dictation.holding {
            return;
        }
        let Some(spec) = text::parse_key_spec(self.settings.dictation_hold_key()) else { return };
        let modifier_released = (spec.ctrl && key == "control") || (spec.alt && key == "alt") || (spec.shift && key == "shift") || (spec.meta && key == "platform");
        if key != spec.key && !modifier_released {
            return;
        }
        self.dictation.holding = false;
        if self.dictation.pressed_at.elapsed() >= Duration::from_millis(MIN_MS) {
            self.stop_dictation(window, cx);
        }
    }

    /// A held modifier of the hold key was released (Ctrl of Ctrl+Space).
    fn dictation_modifiers_changed(&mut self, m: &Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dictation.holding {
            return;
        }
        let Some(spec) = text::parse_key_spec(self.settings.dictation_hold_key()) else { return };
        let released = (spec.ctrl && !m.control) || (spec.alt && !m.alt) || (spec.shift && !m.shift) || (spec.meta && !m.platform);
        if released {
            let key = if spec.ctrl && !m.control { "control" } else if spec.alt && !m.alt { "alt" } else if spec.shift && !m.shift { "shift" } else { "platform" };
            self.dictation_key_up(key, window, cx);
        }
    }

    /// The mic button for a composer footer (DictationControl.tsx MicButton): a stop square while recording.
    pub fn mic_button(&self, owner: Owner, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        if self.settings.dictation_engine() == "off" {
            return div().into_any_element();
        }
        let t = cx.tokens().clone();
        let active = self.dictation.active_for(owner);
        let busy = self.dictation.phase != Phase::Idle && !active;
        let transcribing = self.dictation.owner == Some(owner) && self.dictation.phase == Phase::Transcribing;
        let secs = self.dictation.started.elapsed().as_secs();
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .when(active, |d| d.child(div().mono().t_px(12.5, 16.).text_color(t.foreground).child(format!("{}:{:02}", secs / 60, secs % 60))))
            .when(transcribing, |d| d.child(div().mono().t_px(12., 16.).text_color(t.faint).child(tr!("Wird verschriftlicht …", "Transcribing …"))))
            .child(
                button(id, if active { BtnVariant::Secondary } else { BtnVariant::GhostMuted }, BtnSize::IconSm, cx)
                    .when(busy, |b| b.opacity(0.5))
                    .when(active, |b| b.child(div().size(px(11.)).rounded(px(2.)).bg(t.foreground)))
                    .when(!active, |b| b.child(lucide("mic").size_4()))
                    .on_click(cx.listener(move |ws, _, window, cx| {
                        cx.stop_propagation();
                        ws.toggle_dictation(owner, window, cx);
                    })),
            )
            .into_any_element()
    }

    /// Hex's plate, floating bottom-centre while recording or transcribing (and while it collapses).
    pub fn render_dictation_bubble(&self) -> Option<AnyElement> {
        let d = &self.dictation;
        let shown = matches!(d.phase, Phase::Starting | Phase::Recording | Phase::Transcribing) || d.bubble_until.is_some_and(|u| u > Instant::now());
        shown.then(|| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_6()
                .flex()
                .justify_center()
                .child(crate::dotscope::live_bubble(1.5, d.live.clone()))
                .into_any_element()
        })
    }

    /* ------------------------------------------------------------------ models (Settings › Diktieren) */

    /// First start (or after a failed attempt): download the configured model once; a model the user deleted
    /// stays deleted (marker models/.auto-download, shared with the Electron app).
    pub fn auto_download_model(&mut self, cx: &mut Context<Self>) {
        if self.settings.dictation_engine() != "local" {
            return;
        }
        let m = models::model_or_default(self.settings.dictation_local_model());
        let marker = models::models_dir().join(".auto-download");
        if models::is_installed(m) || marker.exists() {
            return;
        }
        if std::fs::create_dir_all(models::models_dir()).is_err() || std::fs::write(&marker, &m.id).is_err() {
            return;
        }
        let id = m.id.clone();
        self.download_model(&id, cx);
    }

    pub fn download_model(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.dictation.downloads.get(id).is_some_and(|(p, _)| matches!(p.state, ProgressState::Downloading | ProgressState::Verifying)) {
            return;
        }
        let Some(m) = models::find(id) else { return };
        let cancel = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(ModelProgress { id: id.to_string(), state: ProgressState::Downloading, received: models::partial_bytes(m), total: m.bytes, message: None }));
        self.dictation.downloads.insert(id.to_string(), (shared.lock().unwrap().clone(), cancel.clone()));
        cx.notify();
        let (sh, c, idd) = (shared.clone(), cancel.clone(), id.to_string());
        let done = Arc::new(AtomicBool::new(false));
        let done2 = done.clone();
        std::thread::Builder::new()
            .name("model-download".into())
            .spawn(move || {
                let _ = models::download(&idd, &c, &mut |p| *sh.lock().unwrap() = p);
                done2.store(true, Ordering::Relaxed);
            })
            .ok();
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let p = shared.lock().unwrap().clone();
                let finished = done.load(Ordering::Relaxed);
                let alive = this
                    .update(cx, |ws, cx| {
                        if let Some(e) = ws.dictation.downloads.get_mut(&id) {
                            e.0 = p.clone();
                        }
                        if finished {
                            match p.state {
                                ProgressState::Done | ProgressState::Cancelled => {
                                    ws.dictation.downloads.remove(&id);
                                }
                                _ => {}
                            }
                        }
                        cx.notify();
                    })
                    .is_ok();
                if finished || !alive {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn cancel_download(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some((_, c)) = self.dictation.downloads.get(id) {
            c.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    pub fn delete_model(&mut self, id: &str, cx: &mut Context<Self>) {
        self.cancel_download(id, cx);
        self.dictation.downloads.remove(id);
        {
            let mut e = self.dictation.engine.lock().unwrap();
            if e.loaded_model() == Some(id) {
                e.unload();
            }
        }
        models::remove(id);
        cx.notify();
    }

    /// "Testen": load the model and transcribe one second of silence (dictation.ts test).
    pub fn test_dictation(&mut self, cx: &mut Context<Self>) {
        if self.dictation.testing {
            return;
        }
        self.dictation.testing = true;
        self.dictation.test_result = None;
        cx.notify();
        let s = &self.settings;
        let kind = s.dictation_engine().to_string();
        let language = s.dictation_language().to_string();
        let model = models::model_or_default(s.dictation_local_model());
        let (url, server_model, key) = (s.dictation_server_url().to_string(), s.dictation_server_model().to_string(), s.dictation_server_api_key().to_string());
        let engine = self.dictation.engine.clone();
        let secs = |d: Duration| format!("{:.1}", d.as_secs_f32()).replace('.', ",");
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_spawn(async move {
                    let silence = vec![0f32; 16_000];
                    if kind == "server" {
                        let t = Instant::now();
                        let wav = mindpalace_dictation::wav::encode_wav(&silence, 16_000);
                        mindpalace_dictation::server::transcribe(&url, &server_model, &language, &key, &wav)
                            .map(|_| trf!("Verbunden – Testaufnahme in {} s verarbeitet.", "Connected. Test recording transcribed in {} s.", secs(t.elapsed())))
                    } else {
                        let mut e = engine.lock().unwrap();
                        let was = e.loaded_model() == Some(model.id.as_str());
                        let t0 = Instant::now();
                        e.prepare(&model.id)?;
                        let load = t0.elapsed();
                        let t1 = Instant::now();
                        e.transcribe(&model.id, &language, &silence)?;
                        Ok(trf!("{} bereit{}, Testaufnahme in {} s verarbeitet ({}).", "{} ready{}. Test recording transcribed in {} s ({}).",
                            model.name,
                            if was { String::new() } else { trf!(" – geladen in {} s", " (loaded in {} s)", secs(load)) },
                            secs(t1.elapsed()),
                            mindpalace_dictation::engine::device_label()
                        ))
                    }
                })
                .await;
            this.update(cx, |ws, cx| {
                ws.dictation.testing = false;
                ws.dictation.test_result = Some(res);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Hold-to-talk listeners for the window root (capture phase: the key is taken before a focused text field
/// sees it).
pub fn keys(root: Div, cx: &mut Context<Workspace>) -> Div {
    root.capture_key_down(cx.listener(|ws, ev: &KeyDownEvent, window, cx| {
        if ws.dictation_key_down(ev, window, cx) {
            cx.stop_propagation();
        }
    }))
    .capture_key_up(cx.listener(|ws, ev: &KeyUpEvent, window, cx| ws.dictation_key_up(&ev.keystroke.key, window, cx)))
    .on_modifiers_changed(cx.listener(|ws, ev: &ModifiersChangedEvent, window, cx| ws.dictation_modifiers_changed(&ev.modifiers, window, cx)))
}
