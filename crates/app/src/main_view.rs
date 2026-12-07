//! Main view (port of MainView.tsx), being rebuilt piece by piece.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::{Formulating, Workspace};
use gpui_kit::component::input::Textarea;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

impl Workspace {
    pub fn render_main(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let topic = self.selected_topic().map(str::to_owned);
        let entries: Vec<_> = self.data.entries_in(topic.as_deref()).into_iter().cloned().collect();
        let preview = match &self.formulating {
            Formulating::Idle => None,
            Formulating::Running => Some("Claude formuliert …".to_string()),
            Formulating::Failed(e) => Some(e.clone()),
            Formulating::Done { result, model, secs } => Some(format!(
                "{}: {} ({:.1} s)",
                model.clone().unwrap_or_default(),
                result.entries.iter().map(|e| e.title.clone()).collect::<Vec<_>>().join(" · "),
                secs
            )),
        };
        div()
            .id("main-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .w_full()
                    .px_6()
                    .pt_4()
                    .pb_16()
                    .when_some(self.load_error.clone(), |d, e| d.child(div().text_color(t.destructive).child(e)))
                    .child(div().border_1().border_color(t.border).rounded_2xl().bg(t.card).p_3().child(Textarea::new(&self.composer)))
                    .when_some(preview, |d, p| d.child(div().t_sm().text_color(t.muted_foreground).child(p)))
                    .child(div().flex().flex_col().gap_1().children(entries.iter().map(|e| div().t_sm().child(e.title.clone())))),
            )
    }
}
