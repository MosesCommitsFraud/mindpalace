//! Self-contained links. Only the visible content travels, never local IDs, people or original notes.
use crate::history::ToastKind;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::*;
use mindpalace_core::capture::add_drafts;
use mindpalace_core::share::{decode, encode};

impl Workspace {
    pub fn copy_link(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(entry) = self.data.entries.iter().find(|e| e.id == id) else {
            return;
        };
        let message = if let Some(link) = encode(entry) {
            cx.write_to_clipboard(ClipboardItem::new_string(link));
            tr!(
                "Link kopiert. Alle mit dem Link können den Eintrag lesen.",
                "Link copied. Anyone with the link can read the entry."
            )
        } else {
            tr!("Eintrag zu groß für einen Link.", "Entry too large for a link.")
        };
        self.show_toast(message, ToastKind::Plain, cx);
    }

    pub fn receive_link(&mut self, link: &str, cx: &mut Context<Self>) {
        let Some(mut draft) = decode(link) else {
            self.show_toast(
                tr!(
                    "Mindpalace-Link ungültig oder unvollständig.",
                    "Invalid or incomplete Mindpalace link."
                ),
                ToastKind::Plain,
                cx,
            );
            return;
        };
        if let Some(id) = self.selected_topic() {
            draft.topic_path = self.data.topic_path(id);
        }
        self.incoming.push_back(draft);
        cx.notify();
    }

    pub fn render_shared(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.shared.as_ref()?;
        let t = cx.tokens().clone();
        let mut topics: Vec<_> = self
            .data
            .topics
            .iter()
            .filter(|t| !t.archived)
            .map(|t| self.data.topic_path(&t.id))
            .collect();
        topics.sort_by_key(|p| mindpalace_core::markdown::de_key(p));
        let card = div()
            .id("shared-entry")
            .occlude()
            .flex()
            .flex_col()
            .w(rems(42.))
            .max_w(relative(0.94))
            .max_h(relative(0.9))
            .rounded(px(12.))
            .border_1()
            .border_color(modal_border(&t))
            .bg(t.popover)
            .shadow(modal_shadow(&t))
            .child(
                div()
                    .px_4()
                    .pt_4()
                    .t_base()
                    .semibold()
                    .child(tr!("Geteilter Eintrag", "Shared entry")),
            )
            .child(
                div()
                    .id("share-scroll")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.render_draft_form(form, &topics, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .p_3()
                    .border_t_1()
                    .border_color(t.border)
                    .child(
                        button("share-cancel", BtnVariant::Ghost, BtnSize::Sm, cx)
                            .child(tr!("Abbrechen", "Cancel"))
                            .on_click(cx.listener(|ws, _, window, cx| {
                                ws.shared = None;
                                window.focus(&ws.focus, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        button("share-add", BtnVariant::Primary, BtnSize::Sm, cx)
                            .child(lucide("plus").size_4())
                            .child(tr!("Hinzufügen", "Add"))
                            .on_click(cx.listener(|ws, _, window, cx| {
                                let Some(form) = ws.shared.as_ref() else { return };
                                if !form.title_ok(cx) {
                                    form.title.update(cx, |s, cx| s.focus(window, cx));
                                    return;
                                }
                                let draft = form.to_draft(cx);
                                let time = ws.settings.default_reminder_time().to_string();
                                ws.shared = None;
                                window.focus(&ws.focus, cx);
                                ws.commit_toast(
                                    trf!("„{}“ hinzugefügt", "Added “{}”", draft.title),
                                    move |d| {
                                        add_drafts(d, &[draft], "", &time);
                                    },
                                    cx,
                                );
                            })),
                    ),
            );
        Some(
            div()
                .id("share-overlay")
                .occlude()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., if t.dark { 0.45 } else { 0.18 }))
                .child(card)
                .into_any_element(),
        )
    }
}
