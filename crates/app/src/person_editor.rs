//! Person editor (Assignee.tsx AssigneeEditor) as a small modal: code, full name, other names. Also the
//! people actions (add, rename, remove) and copying task lists for Teams / e-mail.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::Entry;
use mindpalace_core::people;

pub struct PersonEdit {
    /// None = a new person.
    pub code: Option<String>,
    pub code_input: Entity<InputState>,
    pub name_input: Entity<InputState>,
    pub alias_input: Entity<InputState>,
    /// "Das bin ich": "ich", "mir", "@ich" in notes mean this person.
    pub is_me: bool,
    pub error: Option<String>,
}

impl Workspace {
    pub fn open_person_editor(&mut self, code: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let info = code.and_then(|c| self.data.assignee_info.get(c)).cloned().unwrap_or_default();
        let code_input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Kürzel, z. B. MS", "Initials, e.g. MS")));
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Voller Name", "Full name")));
        let alias_input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Wird auch genannt (mit Komma getrennt)", "Also known as (separated by commas)")));
        code_input.update(cx, |s, cx| {
            s.set_value(code.unwrap_or("").to_string(), window, cx);
            s.focus(window, cx);
        });
        name_input.update(cx, |s, cx| s.set_value(info.name.clone(), window, cx));
        alias_input.update(cx, |s, cx| s.set_value(info.aliases.join(", "), window, cx));
        let is_me = code.is_some() && self.data.me.as_deref() == code;
        self.person_edit = Some(PersonEdit { code: code.map(str::to_string), code_input, name_input, alias_input, is_me, error: None });
        cx.notify();
    }

    pub fn close_person_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.person_edit.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Speichern: rename (if the code changed) and names, each its own undo step.
    pub fn save_person(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pe) = self.person_edit.as_ref() else { return };
        let raw = pe.code_input.read(cx).value().to_string();
        let name = pe.name_input.read(cx).value().to_string();
        let aliases = pe.alias_input.read(cx).value().to_string();
        let old = pe.code.clone();
        let is_me = pe.is_me;
        let code = match people::clean_code(&raw) {
            Ok(c) => c,
            Err(e) => {
                if let Some(pe) = self.person_edit.as_mut() {
                    pe.error = Some(e);
                }
                cx.notify();
                return;
            }
        };
        match &old {
            None => {
                if self.data.assignees.contains(&code) {
                    if let Some(pe) = self.person_edit.as_mut() {
                        pe.error = Some(trf!("{code} gibt es schon.", "{code} already exists."));
                    }
                    cx.notify();
                    return;
                }
                let c = code.clone();
                self.commit_toast(trf!("Bearbeiter {code} angelegt", "Added assignee {code}"), move |d| people::add_assignee(d, &c), cx);
            }
            Some(from) if *from != code => {
                let mut probe = self.data.clone();
                if let Err(e) = people::rename_assignee(&mut probe, from, &code) {
                    if let Some(pe) = self.person_edit.as_mut() {
                        pe.error = Some(e);
                    }
                    cx.notify();
                    return;
                }
                if !self.data.assignees.contains(from) {
                    // a code that only exists on tasks: put it on the list first
                    let f = from.clone();
                    self.commit(tr!("Bearbeiter übernommen", "Assignee added"), move |d| people::add_assignee(d, &f), cx);
                }
                let (f, c) = (from.clone(), code.clone());
                self.commit_toast(trf!("{from} in {code} umbenannt", "Renamed {from} to {code}"), move |d| { people::rename_assignee(d, &f, &c).ok(); }, cx);
            }
            Some(_) => {
                if !self.data.assignees.contains(&code) {
                    let c = code.clone();
                    self.commit(tr!("Bearbeiter übernommen", "Assignee added"), move |d| people::add_assignee(d, &c), cx);
                }
            }
        }
        let mut probe = self.data.clone();
        if people::set_assignee_info(&mut probe, &code, &name, &aliases) {
            let label = if name.trim().is_empty() { trf!("Name von {code} entfernt", "Name of {code} removed") } else { trf!("Name von {code}: {}", "Name of {code}: {}", name.trim()) };
            let c = code.clone();
            self.commit(label, move |d| { people::set_assignee_info(d, &c, &name, &aliases); }, cx);
        }
        let me_now = self.data.me.as_deref() == Some(code.as_str());
        if is_me != me_now {
            self.set_me(is_me.then_some(code), cx);
        }
        self.close_person_editor(window, cx);
    }

    /// The user's own code: "ich" in notes and "@ich" assign this person.
    pub fn set_me(&mut self, code: Option<String>, cx: &mut Context<Self>) {
        let label = match &code {
            Some(c) => trf!("{c} bist du: „ich“ in Notizen weist {c} zu", "{c} is you: “I” in notes assigns {c}"),
            None => tr!("Eigenes Kürzel entfernt", "Your own initials removed").to_string(),
        };
        self.commit_toast(label, move |d| d.me = code, cx);
    }

    pub fn remove_person(&mut self, code: &str, unassign: bool, cx: &mut Context<Self>) {
        let label = if unassign { trf!("Bearbeiter {code} gelöscht", "Assignee {code} deleted") } else { trf!("Bearbeiter {code} aus der Liste entfernt", "Assignee {code} removed from the list") };
        let c = code.to_string();
        self.commit_toast(label, move |d| people::remove_assignee(d, &c, unassign), cx);
    }

    /// Copies the open tasks of the given people as plain text (Teams / e-mail).
    pub fn copy_tasks(&mut self, blocks: Vec<(Option<String>, Vec<Entry>)>, cx: &mut Context<Self>) {
        let refs: Vec<(Option<String>, Vec<&Entry>)> = blocks.iter().map(|(c, v)| (c.clone(), v.iter().collect())).collect();
        let n: usize = refs.iter().map(|(_, v)| v.len()).sum();
        if n == 0 {
            return;
        }
        let text = people::tasks_to_text(&self.data, &refs);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_toast(if n == 1 { tr!("1 Aufgabe kopiert", "1 task copied").to_string() } else { trf!("{n} Aufgaben kopiert", "{n} tasks copied") }, crate::history::ToastKind::Plain, cx);
    }

    pub fn render_person_editor(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pe = self.person_edit.as_ref()?;
        let t = cx.tokens().clone();
        let field = |label: &'static str, input: &Entity<InputState>| {
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(caps(label, &t))
                .child(div().flex().h_8().items_center().rounded_md().border_1().border_color(t.input).bg(if t.dark { a(t.input, 0.32) } else { t.background }).px_2p5().child(Input::new(input).appearance(false).px_0().t_sm()))
        };
        let card = div()
            .id("person-editor")
            .occlude()
            .flex()
            .flex_col()
            .gap_4()
            .w(rems(26.))
            .max_w(relative(0.9))
            .rounded(px(12.))
            .border_1()
            .border_color(modal_border(&t))
            .bg(t.popover)
            .p_5()
            .shadow(modal_shadow(&t))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().t_base().semibold().child(match &pe.code {
                Some(c) => trf!("Bearbeiter {c}", "Assignee {c}"),
                None => tr!("Neuer Bearbeiter", "New assignee").to_string(),
            }))
            .child(field(tr!("Kürzel", "Initials"), &pe.code_input))
            .child(field(tr!("Voller Name", "Full name"), &pe.name_input))
            .child(field(tr!("Weitere Namen", "Other names"), &pe.alias_input))
            .child(
                div()
                    .id("pe-me")
                    .flex()
                    .items_start()
                    .gap_2p5()
                    .cursor_pointer()
                    .on_click(cx.listener(|ws, _, _, cx| {
                        if let Some(pe) = ws.person_edit.as_mut() {
                            pe.is_me = !pe.is_me;
                        }
                        cx.notify();
                    }))
                    .child(crate::settings_view::switch("pe-me-switch", pe.is_me, cx).mt(px(1.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(div().t_sm().child(tr!("Das bin ich", "This is me")))
                            .child(div().t_xs().text_color(t.muted_foreground).child(tr!(
                                "Sagst du „ich muss …“ oder schreibst @ich, bekommt die Aufgabe dieses Kürzel.",
                                "When you say “I need to …” or write @ich, the task gets these initials."
                            ))),
                    ),
            )
            .when_some(pe.error.clone(), |d, e| d.child(div().t_xs().text_color(t.destructive_foreground).child(e)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("pe-cancel", BtnVariant::Ghost, BtnSize::Sm, cx).child(tr!("Abbrechen", "Cancel")).on_click(cx.listener(|ws, _, w, cx| ws.close_person_editor(w, cx))))
                    .child(button("pe-save", BtnVariant::Primary, BtnSize::Sm, cx).child(tr!("Speichern", "Save")).on_click(cx.listener(|ws, _, w, cx| ws.save_person(w, cx)))),
            );
        Some(
            div()
                .id("person-dim")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., if t.dark { 0.45 } else { 0.18 }))
                .on_mouse_down(MouseButton::Left, cx.listener(|ws, _, w, cx| ws.close_person_editor(w, cx)))
                .child(pop_in(card, "person-pop", 26., 0.9))
                .into_any_element(),
        )
    }
}
