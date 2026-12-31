//! Settings › Geräte: pairing this PC with a team code, an invitation or another device, the list of devices, and
//! the thread between the sync (mindpalace_core::devices) and the palace on screen.

use crate::history::ToastKind;
use crate::select::{SelectOption, select};
use crate::settings_view::{SettingsTab, section, section_with, select_trigger, setting_row, switch};
use crate::state::Selection;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::devices::keys::UserKeys;
use mindpalace_core::devices::{self, CodeKind, Devices, Paired, Snapshot, Status, ToApp, View};
use mindpalace_core::provider_status::AuthStatus;
use mindpalace_core::{ops, settings, time};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;

/// How far entering a code without a palace in it has come.
#[derive(Clone, Copy, PartialEq, Default)]
enum Stage {
    #[default]
    Enter,
    /// "Do you use Mindpalace on another device already?"
    Ask,
    /// Yes: the code has to come from there, or the recovery key.
    Elsewhere,
}

/// An action that wants a second click.
#[derive(Clone, PartialEq)]
enum Sure {
    Remove(String),
    Renew,
    Unpair,
    Erase,
}

struct Offer {
    text: String,
    qr: Vec<Vec<bool>>,
    until: Instant,
    /// How many devices there were when the code was made: one more, and it has been used.
    devices: usize,
}

pub struct DevicesUi {
    pub view: View,
    /// Models behind the gateway, its default first; empty when it has no AI.
    pub models: Vec<String>,
    code: Entity<InputState>,
    name: Entity<InputState>,
    recovery: Entity<InputState>,
    stage: Stage,
    busy: bool,
    error: Option<String>,
    /// The recovery key while it is shown.
    key: Option<String>,
    /// Shown right after pairing: has to be put away by hand.
    key_is_new: bool,
    offer: Option<Offer>,
    sure: Option<Sure>,
    /// Just paired: the gateway's AI has not been looked at yet.
    fresh: bool,
    _subs: Vec<Subscription>,
}

fn code_placeholder() -> &'static str {
    "MP1-…"
}

impl DevicesUi {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let code = cx.new(|cx| InputState::new(window, cx).placeholder(code_placeholder()));
        let name = cx.new(|cx| InputState::new(window, cx));
        name.update(cx, |s, cx| s.set_value(devices::computer_name(), window, cx));
        let recovery = cx.new(|cx| InputState::new(window, cx));
        let subs = vec![
            cx.subscribe_in(&code, window, |ws, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    ws.devices_ui.error = None;
                    ws.devices_ui.stage = Stage::Enter;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => ws.enter_code(window, cx),
                _ => {}
            }),
            cx.subscribe_in(&recovery, window, |ws, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => ws.pair_now(true, window, cx),
                _ => {}
            }),
        ];
        Self {
            view: View::default(),
            models: vec![],
            code,
            name,
            recovery,
            stage: Stage::Enter,
            busy: false,
            error: None,
            key: None,
            key_is_new: false,
            offer: None,
            sure: None,
            fresh: false,
            _subs: subs,
        }
    }

    pub fn paired(&self) -> bool {
        self.view.status != Status::Off
    }
}

/// The pairing lies in the app's own folder: the data folder may be shared by several PCs.
pub fn open() -> (Arc<Devices>, UnboundedReceiver<ToApp>) {
    let dir = settings::user_data_dir().join("sync");
    Devices::open(dir.clone(), Arc::new(UserKeys(dir)))
}

/// "gerade eben", "vor 5 Min.", "29.12., 14:05"
fn ago(ms: i64) -> String {
    use chrono::TimeZone as _;
    let min = (time::now_ms() - ms) / 60_000;
    match min {
        _ if ms == 0 => tr!("noch nie", "never").into(),
        i64::MIN..1 => tr!("gerade eben", "just now").into(),
        1..60 => trf!("vor {min} Min.", "{min} min ago"),
        _ => chrono::Local.timestamp_millis_opt(ms).single().map(|t| t.format(tr!("%d.%m., %H:%M", "%b %-d, %H:%M")).to_string()).unwrap_or_default(),
    }
}

fn qr(text: &str) -> Vec<Vec<bool>> {
    let Ok(c) = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L) else { return vec![] };
    c.to_colors().chunks(c.width()).map(|r| r.iter().map(|m| *m == qrcode::Color::Dark).collect()).collect()
}

/// The code for a camera: always dark on white, with the quiet edge it needs.
fn qr_plate(rows: Vec<Vec<bool>>) -> impl IntoElement {
    let n = rows.len() as f32;
    let cell = (260. / n.max(1.)).floor().max(3.);
    div().flex_shrink_0().rounded(px(8.)).bg(white()).p(px(cell * 4.)).child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                for (y, row) in rows.iter().enumerate() {
                    let mut x = 0;
                    while x < row.len() {
                        let run = row[x..].iter().take_while(|d| **d == row[x]).count();
                        if row[x] {
                            let at = bounds.origin + point(px(x as f32 * cell), px(y as f32 * cell));
                            window.paint_quad(fill(Bounds::new(at, size(px(run as f32 * cell), px(cell))), black()));
                        }
                        x += run;
                    }
                }
            },
        )
        .size(px(n * cell)),
    )
}

impl Workspace {
    // ---- between the sync and the screen ----

    /// The state on screen on its way to the disk; None without a data folder.
    pub fn snapshot(&self) -> Option<Snapshot> {
        let dir = self.settings.data_dir()?;
        Some(self.devices.snapshot(dir, &self.data, &self.chats, self.settings.markdown_mirror()))
    }

    /// After the data of a folder has been read: only a palace that could be read is kept in step.
    pub fn open_palace(&mut self) {
        match self.settings.data_dir().filter(|_| self.load_error.is_none()) {
            Some(dir) => self.devices.use_folder(&dir, &mut self.data),
            None => self.devices.leave_folder(),
        }
        self.devices_ui.view = self.devices.view();
    }

    pub fn start_devices(&mut self, mut rx: UnboundedReceiver<ToApp>, _window: &mut Window, cx: &mut Context<Self>) {
        self.open_palace();
        cx.spawn(async move |this, cx| {
            while let Some(m) = rx.recv().await {
                if this.update(cx, |ws, cx| ws.on_devices(m, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        // "vor 5 Min." and the code's remaining time move on while the page is open
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(20)).await;
                let ok = this.update(cx, |ws, cx| {
                    if ws.devices_ui.offer.as_ref().is_some_and(|o| o.until <= Instant::now()) {
                        ws.devices_ui.offer = None;
                    }
                    if ws.settings_open && ws.settings_tab == SettingsTab::Devices {
                        cx.notify();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn on_devices(&mut self, m: ToApp, cx: &mut Context<Self>) {
        match m {
            ToApp::Save => self.schedule_save(cx),
            ToApp::News => self.devices_news(cx),
            ToApp::Incoming(i) => {
                let mirror = self.settings.markdown_mirror();
                if self.devices.take_in(i, &mut self.data, &mut self.chats, &mut self.steps, mirror) {
                    self.after_outside_change();
                }
                cx.notify();
            }
        }
    }

    /// What was open may be gone.
    fn after_outside_change(&mut self) {
        if let Selection::Topic(id) = &self.selection
            && self.data.topic(id).is_none()
        {
            self.selection = Selection::All;
        }
        if self.current_chat.as_ref().is_some_and(|id| !self.chats.chats.iter().any(|c| c.id == *id)) {
            self.current_chat = None;
        }
    }

    fn devices_news(&mut self, cx: &mut Context<Self>) {
        let v = self.devices.view();
        let old = std::mem::replace(&mut self.devices_ui.view, v.clone());
        if let Some(d) = v.devices.iter().find(|d| d.waiting && !old.devices.iter().any(|o| o.waiting && o.id == d.id)) {
            self.show_toast(trf!("„{}“ möchte sich koppeln: Einstellungen › Geräte", "“{}” wants to pair: Settings › Devices", d.name), ToastKind::Plain, cx);
        }
        if self.devices_ui.offer.as_ref().is_some_and(|o| v.devices.len() > o.devices) {
            self.devices_ui.offer = None;
        }
        if v.status == Status::Current && old.status != Status::Current && (self.devices_ui.fresh || self.devices_ui.models.is_empty()) {
            self.load_team_models(cx);
        }
        if v.status == Status::Off {
            self.devices_ui.models.clear();
            (self.devices_ui.key, self.devices_ui.offer) = (None, None);
        }
        cx.notify();
    }

    /// What needs the user's attention, for the main view.
    pub fn devices_notice(&self) -> Option<String> {
        match &self.devices_ui.view.status {
            Status::AskAboutLoss { gone, total } => Some(trf!("Hier fehlen {gone} von {total} Einträgen. Der Abgleich wartet auf deine Antwort.", "{gone} of {total} entries are missing here. Syncing is waiting for your answer.")),
            Status::Lost(reason) => Some(trf!("Kein Abgleich mehr: {reason}", "No longer syncing: {reason}")),
            _ => self.devices_ui.view.save_error.clone(),
        }
    }

    pub fn open_devices(&mut self, cx: &mut Context<Self>) {
        self.settings_open = true;
        self.settings_tab = SettingsTab::Devices;
        cx.notify();
    }

    // ---- the AI behind the gateway ----

    fn load_team_models(&mut self, cx: &mut Context<Self>) {
        let devices = self.devices.clone();
        cx.spawn(async move |this, cx| {
            let models = devices.ai_models().await;
            this.update(cx, |ws, cx| {
                let fresh = std::mem::take(&mut ws.devices_ui.fresh);
                ws.devices_ui.models = models.unwrap_or_default();
                // whoever has no working AI yet gets the team's; a working one is not replaced unasked
                if fresh && !ws.devices_ui.models.is_empty() && !ws.own_ai_works() {
                    ws.use_team_ai(true, cx);
                    ws.show_toast(tr!("Die Team-KI ist jetzt eingestellt.", "The team AI is now in use."), ToastKind::Plain, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn own_ai_works(&self) -> bool {
        let id = self.settings.active_provider();
        self.settings.provider(id).enabled && self.provider_status.iter().any(|p| p.id == id && p.installed && p.auth.status != AuthStatus::Unauthenticated)
    }

    fn use_team_ai(&mut self, on: bool, cx: &mut Context<Self>) {
        if on {
            let before = self.settings.active_provider().to_string();
            if before != "gateway" {
                self.set_setting("/providers/gateway/before", json!(before), cx);
            }
            self.set_setting("/providers/gateway/enabled", json!(true), cx);
            self.set_setting("/activeProvider", json!("gateway"), cx);
        } else if self.settings.active_provider() == "gateway" {
            let before = Some(self.settings.str_value("/providers/gateway/before").to_string()).filter(|b| !b.is_empty()).unwrap_or_else(|| "claude".into());
            self.set_setting("/activeProvider", json!(before), cx);
        }
        // a provider is no replacement for itself, and the team's AI is none without a pairing
        let fallback = self.settings.fallback_provider();
        if fallback.is_some_and(|f| f == self.settings.active_provider() || (f == "gateway" && !on)) {
            self.set_setting("/fallbackProvider", Value::Null, cx);
            self.set_setting("/fallbackModel", json!(""), cx);
        }
        if self.chat_ui.provider.as_deref() == Some("gateway") && !on {
            (self.chat_ui.provider, self.chat_ui.model) = (None, None);
        }
    }

    /// The providers to choose from; the team's AI only on a paired PC.
    pub fn provider_ids(&self) -> Vec<&'static str> {
        let mut ids = vec!["claude", "codex", "local"];
        if self.devices_ui.paired() || self.settings.active_provider() == "gateway" {
            ids.push("gateway");
        }
        ids
    }

    /// The model the team's AI answers with, as far as known.
    pub fn team_model(&self) -> String {
        let m = self.settings.str_value("/providers/gateway/model");
        if m.is_empty() { self.devices_ui.models.first().cloned().unwrap_or_default() } else { m.to_string() }
    }

    // ---- actions ----

    fn enter_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.devices_ui.code.read(cx).value().to_string();
        match devices::read_code(&text) {
            None => {
                self.devices_ui.error = Some(tr!("Der Code ist unvollständig oder kein Code von Mindpalace.", "The code is incomplete or not one of Mindpalace's.").into());
                cx.notify();
            }
            Some(CodeKind::Joins) => self.pair_now(false, window, cx),
            Some(CodeKind::Starts) => {
                self.devices_ui.stage = Stage::Ask;
                cx.notify();
            }
        }
    }

    fn pair_now(&mut self, recover: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.devices_ui.busy {
            return;
        }
        let Some(now) = self.snapshot().filter(|_| self.load_error.is_none()) else {
            self.devices_ui.error = Some(tr!("Deine Daten auf diesem PC lassen sich gerade nicht lesen. Koppeln geht erst danach wieder.", "Your data on this PC can't be read right now. Pairing works again once that is fixed.").into());
            cx.notify();
            return;
        };
        let u = &mut self.devices_ui;
        let (code, name) = (u.code.read(cx).value().to_string(), u.name.read(cx).value().to_string());
        let recovery = recover.then(|| u.recovery.read(cx).value().trim().to_string());
        if recovery.as_ref().is_some_and(String::is_empty) {
            return;
        }
        (u.busy, u.error) = (true, None);
        cx.notify();
        let devices = self.devices.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = devices.pair(code, name, recovery, now).await;
            this.update_in(cx, |ws, window, cx| {
                let u = &mut ws.devices_ui;
                u.busy = false;
                match res {
                    Err(e) => u.error = Some(e),
                    Ok(how) => {
                        (u.stage, u.fresh) = (Stage::Enter, true);
                        for f in [&u.code, &u.recovery] {
                            f.clone().update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        if how == Paired::First {
                            (u.key, u.key_is_new) = (devices.recovery_key(), true);
                        }
                    }
                }
                ws.devices_news(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Runs a request to the gateway and shows what went wrong.
    fn ask_devices<T: 'static>(&mut self, work: impl Future<Output = Result<T, String>> + 'static, done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static, cx: &mut Context<Self>) {
        if self.devices_ui.busy {
            return;
        }
        (self.devices_ui.busy, self.devices_ui.error, self.devices_ui.sure) = (true, None, None);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = work.await;
            this.update(cx, |ws, cx| {
                ws.devices_ui.busy = false;
                match res {
                    Ok(v) => done(ws, v, cx),
                    Err(e) => ws.devices_ui.error = Some(e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn offer_code(&mut self, cx: &mut Context<Self>) {
        let d = self.devices.clone();
        self.ask_devices(
            async move { d.new_device_code().await },
            |ws, (text, seconds), _| {
                let devices = ws.devices_ui.view.devices.len();
                ws.devices_ui.offer = Some(Offer { qr: qr(&text), text, until: Instant::now() + Duration::from_secs(seconds), devices });
            },
            cx,
        );
    }

    fn sure_now(&mut self, what: Sure, cx: &mut Context<Self>) {
        let d = self.devices.clone();
        match what {
            Sure::Remove(id) => self.ask_devices(async move { d.remove_device(id).await }, |_, (), _| {}, cx),
            Sure::Renew => self.ask_devices(
                async move { d.renew_key().await },
                |ws, (), _| (ws.devices_ui.key, ws.devices_ui.key_is_new) = (ws.devices.recovery_key(), true),
                cx,
            ),
            Sure::Unpair | Sure::Erase => {
                let everywhere = what == Sure::Erase;
                self.ask_devices(
                    async move { d.unpair(everywhere).await },
                    |ws, (), cx| {
                        ws.use_team_ai(false, cx);
                        ws.devices_news(cx);
                        ws.show_toast(tr!("Kopplung beendet. Deine Daten bleiben auf diesem PC.", "Unpaired. Your data stays on this PC."), ToastKind::Plain, cx);
                    },
                    cx,
                )
            }
        }
    }

    // ---- the page ----

    /// A button that asks once more before it acts.
    fn sure_button(&self, id: String, label: &'static str, really: &'static str, what: Sure, cx: &mut Context<Self>) -> AnyElement {
        let asking = self.devices_ui.sure.as_ref() == Some(&what);
        button(SharedString::from(id), if asking { BtnVariant::GhostDanger } else { BtnVariant::Outline }, BtnSize::Default, cx)
            .h_7()
            .when(self.devices_ui.busy, |b| b.opacity(0.6))
            .child(if asking { really } else { label })
            .on_click(cx.listener(move |ws, _, _, cx| {
                if ws.devices_ui.sure.as_ref() == Some(&what) {
                    ws.sure_now(what.clone(), cx);
                } else {
                    ws.devices_ui.sure = Some(what.clone());
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    pub fn devices_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.devices_ui.paired() { self.paired_page(cx) } else { self.pairing_page(cx) }
    }

    fn device_error(&self, t: &crate::theme::Tokens) -> Option<AnyElement> {
        self.devices_ui.error.clone().map(|e| div().text_color(t.destructive_foreground).child(e).into_any_element())
    }

    fn pairing_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        let u = &self.devices_ui;
        let field = |input: &Entity<InputState>| crate::providers_page::text_field(input, &t);
        let mut rows = vec![
            setting_row(
                "Code",
                Some(tr!("Der Team-Code, eine Einladung oder der Code von einem Gerät, das du schon benutzt.", "The team code, an invitation, or the code from a device you already use.").into()),
                (u.stage == Stage::Enter).then(|| self.device_error(&t)).flatten(),
                Some(field(&u.code)),
                &t,
            ),
            setting_row(tr!("Name dieses PCs", "Name of this PC"), Some(tr!("So erscheint er auf deinen anderen Geräten.", "This is how your other devices show it.").into()), None, Some(field(&u.name)), &t),
        ];
        let connect = |id: &'static str, label: &'static str, cx: &mut Context<Self>| button(id, BtnVariant::Primary, BtnSize::Default, cx).h_7().when(u.busy, |b| b.opacity(0.6)).child(if u.busy { tr!("Verbinde …", "Connecting …") } else { label });
        match u.stage {
            Stage::Enter => rows.push(setting_row(
                tr!("Verbinden", "Connect"),
                Some(tr!("Vorher legt Mindpalace eine Sicherung deiner Daten an.", "Mindpalace backs up your data first.").into()),
                None,
                Some(connect("dev-connect", tr!("Verbinden", "Connect"), cx).on_click(cx.listener(|ws, _, window, cx| ws.enter_code(window, cx))).into_any_element()),
                &t,
            )),
            Stage::Ask => rows.push(setting_row(
                tr!("Nutzt du Mindpalace schon auf einem anderen Gerät?", "Do you already use Mindpalace on another device?"),
                Some(tr!("Mit diesem Code beginnst du einen eigenen, neuen Bereich. Er lässt sich später nicht mit einem anderen zusammenlegen.", "This code starts a new area of your own. It can't be joined with another one later.").into()),
                self.device_error(&t),
                Some(
                    div()
                        .flex()
                        .gap_2()
                        .child(button("dev-yes", BtnVariant::Outline, BtnSize::Default, cx).h_7().child(tr!("Ja", "Yes")).on_click(cx.listener(|ws, _, _, cx| {
                            (ws.devices_ui.stage, ws.devices_ui.error) = (Stage::Elsewhere, None);
                            cx.notify();
                        })))
                        .child(connect("dev-no", tr!("Nein, neu anfangen", "No, start fresh"), cx).on_click(cx.listener(|ws, _, window, cx| ws.pair_now(false, window, cx))))
                        .into_any_element(),
                ),
                &t,
            )),
            Stage::Elsewhere => {
                rows.push(setting_row(
                    tr!("Hol dir den Code vom anderen Gerät", "Get the code from the other device"),
                    Some(tr!("Öffne dort Einstellungen › Geräte › Gerät hinzufügen und trage den Code oben ein.", "Open Settings › Devices › Add device there and enter that code above.").into()),
                    None,
                    Some(
                        button("dev-back", BtnVariant::Outline, BtnSize::Default, cx)
                            .h_7()
                            .child(tr!("Zurück", "Back"))
                            .on_click(cx.listener(|ws, _, _, cx| {
                                ws.devices_ui.stage = Stage::Enter;
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                    &t,
                ));
                rows.push(setting_row(
                    tr!("Das andere Gerät ist weg?", "The other device is gone?"),
                    Some(tr!("Mit dem Wiederherstellungsschlüssel und dem Code von oben holst du deinen Bereich zurück.", "Your recovery key together with the code above brings your area back.").into()),
                    self.device_error(&t),
                    Some(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(field(&u.recovery))
                            .child(connect("dev-recover", tr!("Wiederherstellen", "Recover"), cx).on_click(cx.listener(|ws, _, window, cx| ws.pair_now(true, window, cx))))
                            .into_any_element(),
                    ),
                    &t,
                ));
            }
        }
        vec![
            section_with(
                tr!("Koppeln", "Pairing"),
                Some(tr!(
                    "Hält diesen PC mit deinem iPhone und deinen anderen PCs auf demselben Stand und gibt dir die KI deines Teams. Jeder hat seinen eigenen Bereich.",
                    "Keeps this PC in step with your iPhone and your other PCs and gives you your team's AI. Everyone has an area of their own."
                )),
                None,
                rows,
                &t,
            )
            .into_any_element(),
            section(
                tr!("Wer mitlesen kann", "Who can read along"),
                vec![
                    setting_row(tr!("Deine Einträge", "Your entries"), Some(tr!("Sie verlassen diesen PC nur verschlüsselt. Lesen können sie allein deine eigenen Geräte.", "They leave this PC only encrypted. Only your own devices can read them.").into()), None, None, &t),
                    setting_row(tr!("Fragen an die Team-KI", "Questions to the team AI"), Some(tr!("Was du der KI schickst, liest das Modell deines Teams im Klartext. Angehängte Dateien bleiben hier.", "What you send to the AI is read by your team's model in plain text. Attached files stay here.").into()), None, None, &t),
                    setting_row(tr!("Was dein Admin sieht", "What your admin sees"), Some(tr!("Deinen Namen, die Namen deiner Geräte und wie viel Platz du brauchst.", "Your name, the names of your devices and how much room you take.").into()), None, None, &t),
                ],
                &t,
            )
            .into_any_element(),
        ]
    }

    fn paired_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        let u = &self.devices_ui;
        let v = &u.view;
        let mut out = vec![];
        let plain = |id: &'static str, label: &'static str, cx: &mut Context<Self>| button(id, BtnVariant::Outline, BtnSize::Default, cx).h_7().child(label);

        if let Some(key) = u.key.clone().filter(|_| u.key_is_new) {
            out.push(
                section(
                    tr!("Schreib dir diesen Schlüssel auf", "Write this key down"),
                    vec![setting_row(
                        tr!("Wiederherstellungsschlüssel", "Recovery key"),
                        Some(tr!("Gehen alle deine Geräte verloren, kommst du nur damit wieder an deine Daten. Niemand sonst hat ihn, auch dein Admin nicht.", "If you lose all your devices, only this gets your data back. Nobody else has it, not even your admin.").into()),
                        Some(div().mono().t_sm().text_color(t.foreground).child(key.clone()).into_any_element()),
                        Some(
                            div()
                                .flex()
                                .gap_2()
                                .child(plain("key-copy", tr!("Kopieren", "Copy"), cx).on_click(cx.listener(move |ws, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(key.clone()));
                                    ws.show_toast(tr!("Schlüssel kopiert", "Key copied"), ToastKind::Plain, cx);
                                })))
                                .child(button("key-done", BtnVariant::Primary, BtnSize::Default, cx).h_7().child(tr!("Aufgeschrieben", "Written down")).on_click(cx.listener(|ws, _, _, cx| {
                                    (ws.devices_ui.key, ws.devices_ui.key_is_new) = (None, false);
                                    cx.notify();
                                })))
                                .into_any_element(),
                        ),
                        &t,
                    )],
                    &t,
                )
                .into_any_element(),
            );
        }

        // status
        let last = trf!("Zuletzt abgeglichen: {}", "Last synced: {}", ago(v.last_sync));
        let (title, detail): (String, String) = match &v.status {
            Status::Off => Default::default(),
            Status::WaitingForApproval => (tr!("Wartet auf dein anderes Gerät", "Waiting for your other device").into(), tr!("Bestätige diesen PC dort, wo der Code angezeigt wird.", "Confirm this PC on the device that shows the code.").into()),
            Status::Connecting => (tr!("Verbinde …", "Connecting …").into(), last),
            Status::Current => (
                tr!("Auf dem neuesten Stand", "Up to date").into(),
                match v.direct {
                    Some(true) => trf!("{last} · direkt verbunden", "{last} · connected directly"),
                    Some(false) => trf!("{last} · verbunden über ein Relay", "{last} · connected through a relay"),
                    None => last,
                },
            ),
            Status::Offline(reason) => (tr!("Keine Verbindung", "Offline").into(), trf!("{reason} Deine Änderungen werden nachgeholt. {last}", "{reason} Your changes will follow. {last}")),
            Status::Lost(reason) => (tr!("Kopplung verloren", "Pairing lost").into(), trf!("{reason} Trenne diesen PC und kopple ihn neu. Deine Daten bleiben hier.", "{reason} Unpair this PC and pair it again. Your data stays here.")),
            Status::AskAboutLoss { gone, total } => (
                trf!("Hier fehlen {gone} von {total} Einträgen", "{gone} of {total} entries are missing here"),
                tr!("Sollen sie auch auf deinen anderen Geräten gelöscht werden?", "Should they be deleted on your other devices as well?").into(),
            ),
        };
        let control = match &v.status {
            Status::Offline(_) => Some(plain("dev-retry", tr!("Jetzt versuchen", "Try now"), cx).on_click(cx.listener(|ws, _, _, _| ws.devices.try_now())).into_any_element()),
            Status::AskAboutLoss { .. } => Some(
                div()
                    .flex()
                    .gap_2()
                    .child(button("loss-yes", BtnVariant::GhostDanger, BtnSize::Default, cx).h_7().child(tr!("Überall löschen", "Delete everywhere")).on_click(cx.listener(|ws, _, _, _| ws.devices.agree_to_loss())))
                    .child(button("loss-no", BtnVariant::Primary, BtnSize::Default, cx).h_7().child(tr!("Zurückholen", "Bring back")).on_click(cx.listener(|ws, _, _, cx| {
                        ws.devices.bring_back(&mut ws.data, &mut ws.chats, &mut ws.steps);
                        cx.notify();
                    })))
                    .into_any_element(),
            ),
            _ => None,
        };
        let pending = (v.pending > 0 && v.status != Status::Current).then(|| div().child(trf!("{} Änderungen warten", "{} changes waiting", v.pending)).into_any_element());
        out.push(section(tr!("Abgleich", "Sync"), vec![setting_row(title, Some(detail), v.save_error.clone().map(|e| div().text_color(t.destructive_foreground).child(e).into_any_element()).or(pending), control, &t)], &t).into_any_element());

        // who this is, for the operator of the gateway
        let me = self.data.me.clone();
        let name = me.as_ref().map(|c| self.data.assignee_info.get(c).map(|i| i.name.trim()).filter(|n| !n.is_empty()).unwrap_or(c).to_string());
        out.push(
            section(
                tr!("Ich", "Me"),
                vec![setting_row(
                    name.unwrap_or_else(|| tr!("Noch kein Name", "No name yet").into()),
                    Some(tr!("So sieht dich dein Admin am Gateway. Ohne Namen stehen dort nur deine Geräte.", "This is how your admin sees you at the gateway. Without a name, only the names of your devices are visible there.").into()),
                    None,
                    Some(
                        plain("dev-me", if me.is_some() { tr!("Ändern", "Change") } else { tr!("Festlegen", "Set") }, cx)
                            .on_click(cx.listener(move |ws, _, window, cx| {
                                ws.open_person_editor(me.as_deref(), window, cx);
                                if let Some(pe) = ws.person_edit.as_mut() {
                                    pe.is_me = true;
                                }
                            }))
                            .into_any_element(),
                    ),
                    &t,
                )],
                &t,
            )
            .into_any_element(),
        );

        // devices
        let mut rows = vec![];
        for d in v.devices.iter().filter(|d| d.waiting).chain(v.devices.iter().filter(|d| !d.waiting)) {
            let (yes, no) = (d.id.clone(), d.id.clone());
            let (detail, control) = if d.waiting {
                (
                    tr!("Möchte dazukommen und könnte dann alles lesen. Nur zulassen, wenn du es gerade selbst koppelst.", "Wants to join and could then read everything. Only allow it if you are pairing it right now.").to_string(),
                    Some(
                        div()
                            .flex()
                            .gap_2()
                            .child(button(SharedString::from(format!("dev-no-{}", d.id)), BtnVariant::Outline, BtnSize::Default, cx).h_7().child(tr!("Ablehnen", "Decline")).on_click(cx.listener(move |ws, _, _, cx| {
                                let (d, id) = (ws.devices.clone(), no.clone());
                                ws.ask_devices(async move { d.decide_device(id, false).await }, |_, (), _| {}, cx)
                            })))
                            .child(button(SharedString::from(format!("dev-yes-{}", d.id)), BtnVariant::Primary, BtnSize::Default, cx).h_7().child(tr!("Zulassen", "Allow")).on_click(cx.listener(move |ws, _, _, cx| {
                                let (d, id) = (ws.devices.clone(), yes.clone());
                                ws.ask_devices(async move { d.decide_device(id, true).await }, |_, (), _| {}, cx)
                            })))
                            .into_any_element(),
                    ),
                )
            } else if d.this {
                (tr!("Dieser PC", "This PC").to_string(), None)
            } else {
                (trf!("Zuletzt verbunden: {}", "Last connected: {}", ago(d.seen)), Some(self.sure_button(format!("dev-remove-{}", d.id), tr!("Entfernen", "Remove"), tr!("Wirklich entfernen?", "Really remove?"), Sure::Remove(d.id.clone()), cx)))
            };
            rows.push(setting_row(d.name.clone(), Some(detail), None, control, &t));
        }
        if !matches!(v.status, Status::WaitingForApproval | Status::Lost(_)) {
            let offer = u.offer.as_ref().filter(|o| o.until > Instant::now());
            rows.push(setting_row(
                tr!("Gerät hinzufügen", "Add device"),
                Some(match offer {
                    None => tr!("Zeigt einen Code für dein iPhone oder einen weiteren PC.", "Shows a code for your iPhone or another PC.").into(),
                    Some(o) => trf!(
                        "Scanne ihn mit der iPhone-App oder füge ihn am anderen PC ein. Gültig noch {} Min. Er enthält den Schlüssel zu deinen Daten, also nicht weitergeben.",
                        "Scan it with the iPhone app or paste it on the other PC. Valid for {} more min. It contains the key to your data, so don't share it.",
                        (o.until - Instant::now()).as_secs().div_ceil(60)
                    ),
                }),
                self.device_error(&t),
                Some(match offer {
                    None => plain("dev-add", tr!("Code anzeigen", "Show code"), cx).when(u.busy, |b| b.opacity(0.6)).on_click(cx.listener(|ws, _, _, cx| ws.offer_code(cx))).into_any_element(),
                    Some(o) => {
                        let text = o.text.clone();
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap_2()
                            .child(qr_plate(o.qr.clone()))
                            .child(plain("dev-copy", tr!("Als Text kopieren", "Copy as text"), cx).on_click(cx.listener(move |ws, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                                ws.show_toast(tr!("Code kopiert", "Code copied"), ToastKind::Plain, cx);
                            })))
                            .into_any_element()
                    }
                }),
                &t,
            ));
        }
        if !rows.is_empty() {
            out.push(section(tr!("Geräte", "Devices"), rows, &t).into_any_element());
        }

        // two palaces have come together
        let same = ops::same_topics(&self.data);
        if !same.is_empty() {
            let rows = same
                .into_iter()
                .map(|(keep, from)| {
                    let id = SharedString::from(format!("same-{from}"));
                    setting_row(
                        self.data.topic_path(&keep),
                        Some(tr!("Gibt es zweimal mit demselben Namen.", "Exists twice under the same name.").into()),
                        None,
                        Some(
                            button(id, BtnVariant::Outline, BtnSize::Default, cx)
                                .h_7()
                                .child(tr!("Zusammenlegen", "Merge"))
                                .on_click(cx.listener(move |ws, _, _, cx| {
                                    let (keep, from) = (keep.clone(), from.clone());
                                    ws.commit_toast(tr!("Themen zusammengelegt", "Topics merged"), move |d| ops::merge_topics(d, &keep, &from), cx);
                                    ws.after_outside_change();
                                }))
                                .into_any_element(),
                        ),
                        &t,
                    )
                })
                .collect();
            out.push(section(tr!("Doppelte Themen", "Duplicate topics"), rows, &t).into_any_element());
        }

        // AI
        let on = self.settings.active_provider() == "gateway";
        let known = !u.models.is_empty();
        let mut rows = vec![setting_row(
            tr!("Team-KI verwenden", "Use the team AI"),
            Some(if known || on {
                tr!("Formuliert, fasst zusammen und beantwortet Fragen. Das Modell deines Teams liest, was du ihm schickst.", "Writes up, summarizes and answers questions. Your team's model reads what you send it.").into()
            } else {
                tr!("Am Gateway ist keine KI eingerichtet, oder es ist gerade nicht erreichbar.", "No AI is set up at the gateway, or it can't be reached right now.").into()
            }),
            None,
            (known || on).then(|| switch("team-ai", on, cx).on_click(cx.listener(move |ws, _, _, cx| ws.use_team_ai(!on, cx))).into_any_element()),
            &t,
        )];
        if known && on {
            let current = self.settings.str_value("/providers/gateway/model").to_string();
            let label = if current.is_empty() { trf!("Vorgabe ({})", "Default ({})", u.models[0]) } else { current.clone() };
            let opts = self.team_model_options();
            rows.push(setting_row(
                tr!("Modell", "Model"),
                None,
                None,
                Some(select("team-model", select_trigger("team-model-t", None, label, rems(16.), cx), rems(16.), opts, &current, |ws, v, cx| ws.set_setting("/providers/gateway/model", json!(v), cx), cx).into_any_element()),
                &t,
            ));
        }
        out.push(section(tr!("KI", "AI"), rows, &t).into_any_element());

        // security
        let mut rows = vec![];
        if !matches!(v.status, Status::Lost(_) | Status::WaitingForApproval) {
            let shown = u.key.clone().filter(|_| !u.key_is_new);
            let open = shown.is_some();
            rows.push(setting_row(
                tr!("Wiederherstellungsschlüssel", "Recovery key"),
                Some(tr!("Bringt deine Daten zurück, wenn alle Geräte weg sind. Wer ihn hat, kann alles lesen.", "Brings your data back when all devices are gone. Whoever has it can read everything.").into()),
                shown.map(|k| div().mono().t_sm().text_color(t.foreground).child(k).into_any_element()),
                Some(
                    plain("key-show", if open { tr!("Verbergen", "Hide") } else { tr!("Anzeigen", "Show") }, cx)
                        .on_click(cx.listener(move |ws, _, _, cx| {
                            (ws.devices_ui.key, ws.devices_ui.key_is_new) = (if open { None } else { ws.devices.recovery_key() }, false);
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
                &t,
            ));
            rows.push(setting_row(
                tr!("Gerät verloren oder gestohlen?", "Device lost or stolen?"),
                Some(tr!("Ein neuer Schlüssel sperrt alle anderen Geräte aus. Du koppelst sie danach neu und schreibst dir den neuen Schlüssel auf.", "A new key locks out all other devices. Pair them again afterwards and write down the new key.").into()),
                None,
                Some(self.sure_button("key-renew".into(), tr!("Neuer Schlüssel", "New key"), tr!("Alle anderen aussperren?", "Lock out all others?"), Sure::Renew, cx)),
                &t,
            ));
        }
        rows.push(setting_row(
            tr!("Diesen PC trennen", "Unpair this PC"),
            Some(tr!("Deine Daten bleiben hier, werden aber nicht mehr abgeglichen.", "Your data stays here but is no longer synced.").into()),
            None,
            Some(self.sure_button("dev-unpair".into(), tr!("Trennen", "Unpair"), tr!("Wirklich trennen?", "Really unpair?"), Sure::Unpair, cx)),
            &t,
        ));
        if !matches!(v.status, Status::Lost(_) | Status::WaitingForApproval) {
            rows.push(setting_row(
                tr!("Alles am Gateway löschen", "Delete everything at the gateway"),
                Some(tr!("Trennt alle deine Geräte und löscht dort die verschlüsselte Kopie. Auf den Geräten bleiben die Daten.", "Unpairs all your devices and deletes the encrypted copy there. The data stays on the devices.").into()),
                None,
                Some(self.sure_button("dev-erase".into(), tr!("Löschen", "Delete"), tr!("Wirklich löschen?", "Really delete?"), Sure::Erase, cx)),
                &t,
            ));
        }
        out.push(section(tr!("Sicherheit", "Security"), rows, &t).into_any_element());
        out
    }

    /// The team's models for a select; "" = whatever the gateway prefers.
    pub fn team_model_options(&self) -> Vec<SelectOption> {
        let models = &self.devices_ui.models;
        let first = models.first().map(|m| trf!("Vorgabe ({m})", "Default ({m})")).unwrap_or_else(|| tr!("Vorgabe", "Default").into());
        let set = self.settings.str_value("/providers/gateway/model").to_string();
        let mut out = vec![SelectOption::new("", first)];
        if !set.is_empty() && !models.contains(&set) {
            out.push(SelectOption::new(set.clone(), set));
        }
        out.extend(models.iter().map(|m| SelectOption::new(m.clone(), m.clone())));
        out
    }
}

/// Takes the kept text `version` out of an entry; `take`: puts it in place of the present one.
fn settle(e: &mut mindpalace_core::model::Entry, version: &str, take: bool) {
    let Some(Value::Array(list)) = e.extra.get_mut("versions") else { return };
    let Some(at) = list.iter().position(|v| v.get("id").and_then(Value::as_str) == Some(version)) else { return };
    let v = list.remove(at);
    if list.is_empty() {
        e.extra.shift_remove("versions");
    }
    e.updated_at = time::now_ms();
    if take {
        match (v.get("field").and_then(Value::as_str), v.get("value")) {
            (Some("title"), Some(Value::String(s))) => e.title = s.clone(),
            (Some("body"), Some(Value::String(s))) => e.body = s.clone(),
            (Some("bullets"), Some(Value::Array(a))) => e.bullets = a.iter().filter_map(Value::as_str).map(String::from).collect(),
            _ => {}
        }
    }
}

impl Workspace {
    /// Texts that two devices had changed without knowing of each other: the one that lost is kept here until the
    /// user decides.
    pub fn other_versions(&self, e: &mindpalace_core::model::Entry, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = e.extra.get("versions")?.as_array().filter(|l| !l.is_empty())?;
        let t = cx.tokens().clone();
        let mut col = div().mt_1p5().flex().flex_col().gap_1p5();
        for v in list {
            let id = v.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
            let text = match v.get("value") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(|b| format!("• {b}")).collect::<Vec<_>>().join("\n"),
                _ => continue,
            };
            let label = match v.get("field").and_then(Value::as_str) {
                Some("title") => tr!("Anderer Titel", "Other title"),
                Some("bullets") => tr!("Andere Stichpunkte", "Other bullet points"),
                _ => tr!("Anderer Text", "Other text"),
            };
            let act = |name: &'static str, label: &'static str, take: bool, cx: &mut Context<Self>| {
                let (entry, id) = (e.id.clone(), id.clone());
                button(SharedString::from(format!("{name}-{id}")), BtnVariant::Outline, BtnSize::Xs, cx).child(label).on_click(cx.listener(move |ws, _, _, cx| {
                    cx.stop_propagation();
                    let (entry, id) = (entry.clone(), id.clone());
                    ws.commit_toast(
                        if take { tr!("Fassung übernommen", "Version restored") } else { tr!("Fassung verworfen", "Version dropped") },
                        move |d| {
                            if let Some(e) = d.entries.iter_mut().find(|e| e.id == entry) {
                                settle(e, &id, take);
                            }
                        },
                        cx,
                    );
                }))
            };
            let when = v.get("at").and_then(Value::as_i64).map(ago).unwrap_or_default();
            col = col.child(
                div()
                    .rounded_control()
                    .border_1()
                    .border_color(t.border)
                    .bg(t.muted)
                    .px_2p5()
                    .py_1p5()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().t_xs().text_color(t.muted_foreground).child(trf!("{label} von einem anderen Gerät · {when}", "{label} from another device · {when}")))
                    .child(div().t_sm().child(text))
                    .child(div().flex().gap_2().child(act("ver-take", tr!("Übernehmen", "Use this"), true, cx)).child(act("ver-drop", tr!("Verwerfen", "Discard"), false, cx))),
            );
        }
        Some(col.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::qr;

    #[test]
    fn a_pairing_code_fits_into_a_qr_code() {
        let rows = qr(&format!("MP1-{}", "A7".repeat(120)));
        assert!(rows.len() > 20 && rows.iter().all(|r| r.len() == rows.len()));
        assert!(rows[0][0] && !rows[7][7] && rows[6][6]);
    }
}

/// Builds and lays out every state of the page and of what sync adds elsewhere, on gpui's test platform: no window
/// opens. Nobody sees the result, but nothing panics and every element id is unique enough to render.
#[cfg(test)]
mod screens {
    use super::*;
    // gpui's macro expands to a plain #[test], which the glob above would turn into gpui's again
    use core::prelude::v1::test;
    use crate::state::Selection;
    use mindpalace_core::devices::Device;
    use mindpalace_core::i18n::{Lang, set_lang};
    use mindpalace_core::model::{Entry, MindpalaceData};
    use mindpalace_core::storage;

    fn data() -> MindpalaceData {
        let mut d = MindpalaceData::default();
        for id in ["t1", "t2"] {
            d.topics.push(serde_json::from_value(json!({ "id": id, "name": "Garten" })).unwrap());
        }
        let versions = json!([
            { "id": "v1", "field": "title", "value": "Hecke stutzen", "at": 1 },
            { "id": "v2", "field": "body", "value": "Am Samstag", "at": time::now_ms() },
            { "id": "v3", "field": "bullets", "value": ["Schere", "Leiter"], "at": 0 },
        ]);
        let mut e = Entry { id: "e1".into(), title: "Hecke schneiden".into(), body: "Am Sonntag".into(), topic_id: Some("t1".into()), ..Default::default() };
        e.extra.insert("versions".into(), versions);
        d.entries.push(e);
        d
    }

    #[gpui_kit::test]
    fn every_state_can_be_drawn(cx: &mut TestAppContext) {
        let _language = crate::settings_search::test_language(Lang::De);
        let dir = std::env::temp_dir().join(format!("mindpalace-screens-{}", mindpalace_core::model::uid()));
        let (user, folder) = (dir.join("user"), dir.join("data"));
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        storage::save_all(&folder, &data(), false).unwrap();
        std::fs::write(user.join("settings.json"), json!({ "dataDir": folder }).to_string()).unwrap();
        // SAFETY: no other test of this crate reads or writes the environment
        unsafe { std::env::set_var("MINDPALACE_USER_DATA", &user) };
        cx.update(crate::init_ui);
        let (ws, cx) = cx.add_window_view(Workspace::new);

        let mut draw = |what: &str, change: &mut dyn FnMut(&mut Workspace, &mut Window, &mut Context<Workspace>)| {
            for lang in [Lang::De, Lang::En] {
                set_lang(lang);
                eprintln!("{what} {lang:?}");
                cx.update(|window, cx| {
                    ws.update(cx, |ws, cx| {
                        change(ws, window, cx);
                        cx.notify();
                    });
                });
                cx.run_until_parked();
                cx.update(|window, cx| window.draw(cx).clear(cx));
            }
        };

        draw("entries", &mut |ws, _, _| {
            assert_eq!((ws.data.entries.len(), ws.load_error.clone()), (1, None));
            ws.selection = Selection::All;
            ws.expanded.insert("e1".into());
        });
        for gone in [false, true] {
            draw("editing while it changes elsewhere", &mut |ws, window, cx| {
                ws.devices_ui.view.status = Status::Current;
                ws.data = data();
                ws.start_edit("e1", window, cx);
                ws.data.entries[0].due = Some("2027-01-04".into());
                if gone {
                    ws.data.entries.clear();
                }
            });
        }
        draw("page, not paired", &mut |ws, _, _| {
            (ws.edit, ws.data) = (None, data());
            ws.devices_ui.view.status = Status::Off;
        });
        draw("page, not paired", &mut |ws, _, cx| ws.open_devices(cx));
        draw("a wrong code", &mut |ws, window, cx| {
            ws.devices_ui.code.clone().update(cx, |s, cx| s.set_value("MP1-NEIN", window, cx));
            ws.enter_code(window, cx);
            assert!(ws.devices_ui.error.is_some());
        });
        for stage in [Stage::Ask, Stage::Elsewhere] {
            draw("asking", &mut |ws, _, _| (ws.devices_ui.stage, ws.devices_ui.busy) = (stage, stage == Stage::Elsewhere));
        }

        let device = |id: &str, waiting, this| Device { id: id.into(), name: format!("Gerät {id}"), seen: 1, waiting, this };
        let devices = vec![device("a", false, true), device("b", false, false), device("c", true, false)];
        for status in [
            Status::WaitingForApproval,
            Status::Connecting,
            Status::Current,
            Status::Offline("Kein Netz.".into()),
            Status::Lost("Entfernt.".into()),
            Status::AskAboutLoss { gone: 30, total: 40 },
        ] {
            draw(&format!("{status:?}"), &mut |ws, _, _| {
                let u = &mut ws.devices_ui;
                u.view = View { status: status.clone(), devices: devices.clone(), direct: Some(false), pending: 3, last_sync: 1, ..Default::default() };
                (u.busy, u.models, u.sure) = (false, vec!["klein".into(), "gross".into()], Some(Sure::Unpair));
                (u.key, u.key_is_new) = (Some("ABCD-EFGH".into()), status == Status::Current);
                let text = format!("MP1-{}", "A7".repeat(120));
                u.offer = Some(Offer { qr: qr(&text), text, until: Instant::now() + Duration::from_secs(600), devices: 3 });
                assert_eq!(ops::same_topics(&ws.data).len(), 1);
            });
        }
        draw("team AI", &mut |ws, _, cx| {
            ws.use_team_ai(true, cx);
            assert_eq!(ws.settings.active_provider(), "gateway");
        });
        for tab in [SettingsTab::General, SettingsTab::Providers, SettingsTab::Devices] {
            draw("settings with the team AI", &mut |ws, _, _| ws.settings_tab = tab);
        }
        draw("main view with a notice", &mut |ws, _, _| {
            ws.settings_open = false;
            ws.devices_ui.view.status = Status::AskAboutLoss { gone: 30, total: 40 };
            assert!(ws.devices_notice().is_some());
        });
        draw("chat", &mut |ws, _, _| ws.chat_open = true);
        draw("a version taken", &mut |ws, _, _| {
            ws.chat_open = false;
            if let Some(e) = ws.data.entries.first_mut() {
                settle(e, "v1", true);
                settle(e, "v3", false);
                assert_eq!((e.title.as_str(), e.bullets.len()), ("Hecke stutzen", 0));
            }
        });
        draw("back to the AI from before", &mut |ws, _, cx| {
            ws.use_team_ai(false, cx);
            assert_ne!(ws.settings.active_provider(), "gateway");
        });
        std::fs::remove_dir_all(&dir).ok();
    }
}
