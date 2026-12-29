//! App.tsx Onboarding: pick the data folder, connect an AI, "Los geht's". Shown while no data folder is set.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::provider_status::{AuthStatus, open_login};
use mindpalace_core::storage;

impl Workspace {
    pub fn needs_onboarding(&self) -> bool {
        self.settings.data_dir().is_none()
    }

    pub fn pick_data_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(tr!("Ordner wählen", "Choose folder").into()) });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| {
                    this.onboarding_dir = Some(p);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// "Los geht's": store the folder and load (or start) the data there.
    pub fn finish_onboarding(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.onboarding_dir.clone() else { return };
        self.set_setting("/dataDir", serde_json::Value::String(dir.display().to_string()), cx);
        match storage::load(&dir) {
            Ok(d) => {
                self.data = d.unwrap_or_default();
                self.load_error = None;
            }
            Err(e) => self.load_error = Some(format!("{e:#}")),
        }
        self.chats = storage::load_chats(&dir);
        self.steps.clear();
        self.open_palace();
        cx.notify();
    }

    pub fn login_provider(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Err(e) = open_login(&self.settings, id, self.settings.codex_home()) {
            self.show_toast(e, crate::history::ToastKind::Plain, cx);
        }
    }

    pub fn render_onboarding(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let group = || div().flex().flex_col().rounded(px(10.)).border_1().border_color(t.border).bg(t.card).shadow(plate_shadow(&t));
        let rows = ["claude", "codex"].map(|id| {
            let st = self.provider_status.iter().find(|s| s.id == id);
            let label = if id == "claude" { "Claude Code" } else { "Codex" };
            let status = match st {
                None => tr!("Prüfe …", "Checking …").to_string(),
                Some(s) if !s.installed => tr!("Nicht installiert", "Not installed").to_string(),
                Some(s) if s.auth.status == AuthStatus::Authenticated => trf!("Bereit{}", "Ready{}", s.version.as_deref().map(|v| format!(", {v}")).unwrap_or_default()),
                Some(_) => tr!("Installiert, nicht angemeldet", "Installed, not signed in").to_string(),
            };
            let can_login = st.is_some_and(|s| s.installed && s.auth.status != AuthStatus::Authenticated);
            let ready = st.is_some_and(|s| s.installed && s.auth.status == AuthStatus::Authenticated);
            div()
                .flex()
                .min_h_12()
                .items_center()
                .gap_3()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(a(t.border, 0.5))
                .child(provider_icon_for(id, &self.settings).size_4())
                .child(div().min_w_0().flex_1().child(div().t_sm().medium().child(label)).child(div().mono().t_px(12., 16.).text_color(t.faint).child(status)))
                // ready: a lit Hex dot, otherwise a dim cell
                .child(lit_dot(ready, 6., &t))
                .when(st.is_some_and(|s| !s.installed) || self.cli_install.get(id).is_some_and(|p| p.busy()), |d| d.children(self.cli_install_control(id, cx)))
                .when(can_login, |d| {
                    d.child(
                        button(SharedString::from(format!("login-{id}")), BtnVariant::Outline, BtnSize::Xs, cx)
                            .child(lucide("log-in").size_3p5())
                            .child(tr!("Anmelden", "Sign in"))
                            .on_click(cx.listener(move |ws, _, _, cx| ws.login_provider(id, cx))),
                    )
                })
        });
        let dir = self.onboarding_dir.clone();
        div()
            .id("onboarding")
            .flex()
            .flex_col()
            .size_full()
            .overflow_y_scroll()
            .bg(t.background)
            .child(div().h(px(40.)).w_full().flex_shrink_0().window_control_area(WindowControlArea::Drag))
            .child(
                div()
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .justify_center()
                    .gap_6()
                    .w_full()
                    .max_w(rems(36.))
                    .px_6()
                    .pb_16()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(div().flex().items_center().gap_3().child(img(self.logo.clone()).size_6()).child(tracked("MINDPALACE", px(2.)).t_px(12.5, 16.).font_weight(FontWeight(640.))))
                            .child(div().text_size(rems(1.5)).line_height(rems(2.)).semibold().child(tr!("Willkommen.", "Welcome.")))
                            .child(div().t_sm().text_color(t.muted_foreground).child(tr!("Gedanken und Aufgaben schnell erfassen. Die KI formuliert sie aus und sortiert sie in deine Themen. Alles bleibt lokal auf deinem Rechner.", "Capture thoughts and tasks quickly. The AI writes them up and sorts them into your topics. Everything stays on your computer."))),
                    )
                    .child(
                        div().flex().flex_col().gap_2p5().child(div().flex().items_center().gap_2().px_1().child(div().mono().t_px(12., 16.).text_color(t.faint).child("01")).child(caps(tr!("Speicherort", "Storage"), &t))).child(
                            group().child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_3()
                                    .px_4()
                                    .py_3()
                                    .child(div().t_xs().text_color(t.muted_foreground).child(tr!("Hier liegen deine Daten als mindpalace.json, dazu eine Markdown-Datei pro Thema und tägliche Sicherungen. Ein OneDrive-Ordner eignet sich gut.", "Your data is kept here as mindpalace.json, with one Markdown file per topic and daily backups. A OneDrive folder works well.")))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                button("pick-dir", BtnVariant::Outline, BtnSize::Sm, cx)
                                                    .child(lucide("folder-open").size_4())
                                                    .child(tr!("Ordner wählen …", "Choose folder …"))
                                                    .on_click(cx.listener(|ws, _, _, cx| ws.pick_data_dir(cx))),
                                            )
                                            .when_some(dir.clone(), |d, p| d.child(div().min_w_0().truncate().mono().t_px(12., 16.).text_color(t.muted_foreground).child(p.display().to_string()))),
                                    ),
                            ),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .child(div().flex().items_center().gap_2().px_1().child(div().mono().t_px(12., 16.).text_color(t.faint).child("02")).child(caps(tr!("KI verbinden", "Connect AI"), &t)))
                            .child(
                                group()
                                    .child(div().px_4().py_3().t_xs().text_color(t.muted_foreground).child(tr!("Mindpalace nutzt Claude Code oder Codex mit deinem Claude- bzw. ChatGPT-Abo, oder ein lokales Modell (in den Einstellungen unter Anbieter). Hast du einen Team-Code, trag ihn danach in den Einstellungen unter Geräte ein.", "Mindpalace uses Claude Code or Codex with your Claude or ChatGPT subscription, or a local model (in Settings under Providers). If you have a team code, enter it afterwards in Settings under Devices.")))
                                    .children(rows),
                            )
                            .child(
                                div().flex().child(
                                    button("recheck", BtnVariant::GhostMuted, BtnSize::Xs, cx).child(tr!("Erneut prüfen", "Check again")).on_click(cx.listener(|ws, _, _, cx| ws.refresh_provider_status(cx))),
                                ),
                            ),
                    )
                    .child(
                        div().flex().justify_end().child(
                            button("onboard-go", BtnVariant::Primary, BtnSize::Default, cx)
                                .when(dir.is_none(), |b| b.opacity(0.5))
                                .child(tr!("Los geht's", "Get started"))
                                .on_click(cx.listener(|ws, _, _, cx| ws.finish_onboarding(cx))),
                        ),
                    ),
            )
            .into_any_element()
    }
}
