use crate::{
    history::ToastKind,
    select::{MenuEntry, menu},
    state::Selection,
    theme::ActiveTokens as _,
    ui::*,
    workspace::Workspace,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use mindpalace_core::cloud::{Login, SERVICES, Service};
use mindpalace_core::{
    model::MindpalaceData,
    resources::{Content, Preview as _, Resource, modified, provider},
};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Panel {
    open: bool,
    entering_link: bool,
    search_collapsed: bool,
    cloud: Option<Service>,
    request: Option<String>,
    results: Vec<Resource>,
    entry: Option<String>,
    preview: Option<(String, std::sync::Arc<str>)>,
    pending_preview: Option<String>,
    /// The resource whose preview opens in the large viewer once loaded.
    pending_large: bool,
    /// Large viewer: (file name, text, wrap lines).
    viewer: Option<(String, std::sync::Arc<str>, bool)>,
    matches: std::cell::RefCell<std::collections::HashMap<String, (String, std::sync::Weak<str>, bool)>>,
}
#[derive(Clone)]
enum Owner {
    Topic(String),
    Entry(String),
}
impl Owner {
    fn list<'a>(&self, data: &'a mut MindpalaceData) -> Option<&'a mut Vec<Resource>> {
        match self {
            Self::Topic(id) => Some(&mut data.topics.iter_mut().find(|t| t.id == *id)?.resources),
            Self::Entry(id) => Some(&mut data.entries.iter_mut().find(|e| e.id == *id)?.resources),
        }
    }
}
impl Workspace {
    pub fn entry_resources(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(e) = self.data.entries.iter().find(|e| e.id == id) else {
            return;
        };
        self.select(e.topic_id.clone().map(Selection::Topic).unwrap_or(Selection::Unsorted), cx);
        if self.main_width >= 1040. {
            self.main_rows.scroll_to_top()
        } else {
            self.main_rows.scroll_to_bottom()
        }
        self.resources = Panel {
            entry: Some(id.into()),
            open: true,
            ..Default::default()
        };
        cx.notify()
    }
    fn resource_target(&self) -> Option<Owner> {
        if !self.search.trim().is_empty() {
            return None;
        }
        if let Some(id) = &self.resources.entry {
            if self.data.entries.iter().any(|e| e.id == *id) {
                return Some(Owner::Entry(id.clone()));
            }
        }
        if let Selection::Topic(id) = &self.selection {
            return Some(Owner::Topic(id.clone()));
        }
        None
    }
    fn load_resources(&mut self, owner: Owner, paths: Vec<PathBuf>, copy: bool, cx: &mut Context<Self>) {
        let dir = self.settings.data_dir();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    paths
                        .iter()
                        .map(|p| Resource::file(p, copy).map_err(|e| format!("{} · {e}", p.display())))
                        .collect::<Result<Vec<_>, _>>()
                })
                .await;
            this.update(cx, |ws, cx| {
                if dir == ws.settings.data_dir() {
                    ws.add_resources(owner, result, cx)
                }
            })
            .ok();
        })
        .detach()
    }
    fn add_resources(&mut self, owner: Owner, result: Result<Vec<Resource>, String>, cx: &mut Context<Self>) {
        match result {
            Err(e) => self.show_toast(e, ToastKind::Plain, cx),
            Ok(items) => {
                if owner.list(&mut self.data).is_none() {
                    self.show_toast(tr!("Ziel nicht gefunden", "Destination missing"), ToastKind::Plain, cx);
                    return;
                }
                self.commit_toast(
                    tr!("Ressourcen hinzugefügt", "Resources added"),
                    move |d| owner.list(d).unwrap().extend(items),
                    cx,
                )
            }
        }
    }
    fn resource_menu(&self, owner: Owner, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut items = Vec::new();
        for (label, path) in sync_roots() {
            let choices = [
                (false, tr!("Dateien auswählen …", "Choose files …")),
                (true, tr!("Ordner auswählen …", "Choose folder …")),
            ]
            .into_iter()
            .map(|(folder, title)| {
                let target = owner.clone();
                MenuEntry::item(if folder { "folder" } else { "file" }, title, move |_, cx| {
                    let owner = target.clone();
                    let root = path.clone();
                    cx.spawn(async move |this, cx| {
                        let result = cx
                            .background_spawn(async move { mindpalace_core::cloud::pick_local(&root, folder) })
                            .await;
                        this.update(cx, |ws, cx| match result {
                            Ok(paths) if !paths.is_empty() => ws.load_resources(owner, paths, false, cx),
                            Err(e) => ws.show_toast(e.to_string(), ToastKind::Plain, cx),
                            _ => (),
                        })
                        .ok();
                    })
                    .detach()
                })
            })
            .collect();
            items.push(MenuEntry::sub(format!("service:{label}"), label, choices))
        }
        for (icon, label, copy, folder) in [
            ("files", tr!("Dateien oder Mails kopieren", "Copy files or emails"), true, false),
            ("file", tr!("Dateien verknüpfen", "Link files"), false, false),
            ("folder", tr!("Ordner verknüpfen", "Link folders"), false, true),
        ] {
            let target = owner.clone();
            items.push(MenuEntry::item(icon, label, move |_, cx| {
                let owner = target.clone();
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: !folder,
                    directories: folder,
                    multiple: true,
                    prompt: Some(label.into()),
                });
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(Some(paths))) = rx.await {
                        this.update(cx, |ws, cx| ws.load_resources(owner, paths, copy, cx)).ok();
                    }
                })
                .detach()
            }))
        }
        items.push(MenuEntry::item("link-2", tr!("Link eingeben …", "Enter link …"), |ws, cx| {
            ws.resources.entering_link = true;
            ws.resources.cloud = None;
            cx.notify()
        }));
        for (icon, label, link) in [
            ("link", tr!("Link einfügen", "Paste link"), true),
            ("code", tr!("Code aus Zwischenablage", "Paste code"), false),
        ] {
            let owner = owner.clone();
            items.push(MenuEntry::item(icon, label, move |ws, cx| {
                let s = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
                ws.add_resources(
                    owner.clone(),
                    Resource::paste(s, link).map(|r| vec![r]).map_err(|e| e.to_string()),
                    cx,
                )
            }))
        }
        items.push(MenuEntry::sub(
            "cloud",
            tr!("Online auswählen", "Choose online"),
            SERVICES
                .into_iter()
                .map(|service| {
                    MenuEntry::item_win(format!("service:{}", service.name()), service.name(), move |ws, window, cx| {
                        ws.cloud_query.update(cx, |field, cx| field.set_value("", window, cx));
                        ws.resources.entering_link = false;
                        ws.resources.cloud = Some(service);
                        ws.resources.request = None;
                        ws.resources.results.clear();
                        cx.notify()
                    })
                })
                .collect(),
        ));
        menu(
            "resource-add",
            button("resource-plus", BtnVariant::Outline, BtnSize::Sm, cx)
                .child(lucide("plus").size_4())
                .child(tr!("Hinzufügen", "Add")),
            items,
            rems(16.),
            cx,
        )
    }
    pub fn resource_panel(&self, d: &crate::state::Derived, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = cx.tokens().clone();
        let target = self.resource_target();
        let query = self.search.trim().to_lowercase();
        let search = !query.is_empty();
        if target.is_none() && !search {
            return None;
        }
        self.resources.matches.borrow_mut().retain(|_, (_, src, _)| src.strong_count() > 0);
        let mut rows = Vec::new();
        let mut title = tr!("Ressourcen", "Resources").to_string();
        let mut append = |owner: Owner, label: &str, list: &[Resource]| {
            for r in list {
                if search
                    && !label.to_lowercase().contains(&query)
                    && !r.name.to_lowercase().contains(&query)
                    && !match &r.content {
                        Content::Text(s) => {
                            let mut cache = self.resources.matches.borrow_mut();
                            if let Some((q, src, found)) = cache.get(&r.id)
                                && q == &query
                                && src.ptr_eq(&std::sync::Arc::downgrade(s))
                            {
                                *found
                            } else {
                                let found = s.to_lowercase().contains(&query);
                                cache.insert(r.id.clone(), (query.clone(), std::sync::Arc::downgrade(s), found));
                                found
                            }
                        }
                        Content::Web(url) => url.to_lowercase().contains(&query),
                        Content::Path { path, .. } => path.to_lowercase().contains(&query),
                        _ => false,
                    }
                {
                    continue;
                }
                rows.push((owner.clone(), label.to_owned(), r.clone()))
            }
        };
        for topic in &self.data.topics {
            if matches!(&target,Some(Owner::Topic(id)) if topic.id==*id)
                || search && (!d.archived_topics.contains(&topic.id) || self.search_archive)
            {
                append(Owner::Topic(topic.id.clone()), &topic.name, &topic.resources)
            }
        }
        for e in &self.data.entries {
            let direct = matches!(&target,Some(Owner::Entry(id)) if e.id==*id);
            if direct {
                title = format!("{title} · {}", e.title)
            }
            if direct
                || matches!(&target,Some(Owner::Topic(id)) if e.topic_id.as_ref()==Some(id)) && !e.archived
                || search && ((!e.archived && !e.topic_id.as_ref().is_some_and(|id| d.archived_topics.contains(id))) || self.search_archive)
            {
                append(Owner::Entry(e.id.clone()), &e.title, &e.resources)
            }
        }
        if search && rows.is_empty() {
            return None;
        }
        let open = if search {
            !self.resources.search_collapsed
        } else {
            self.resources.open
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(t.border)
            .p_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        button("resources-toggle", BtnVariant::Ghost, BtnSize::Sm, cx)
                            .flex_1()
                            .min_w_0()
                            .justify_start()
                            .child(lucide("paperclip").size_4())
                            .child(div().truncate().child(format!("{title} ({})", rows.len())))
                            .child(lucide(if open { "chevron-up" } else { "chevron-down" }).size_4())
                            .on_click(cx.listener(move |ws, _, _, cx| {
                                if search {
                                    ws.resources.search_collapsed = !ws.resources.search_collapsed;
                                    ws.resources.preview = None
                                } else if ws.resources.open {
                                    ws.resources = Panel::default()
                                } else {
                                    ws.resources.open = true
                                }
                                cx.notify()
                            })),
                    )
                    .when_some(target.clone().filter(|_| open), |el, o| el.child(self.resource_menu(o, cx))),
            );
        if open {
            if !search && self.resources.entering_link {
                panel = panel.child(
                    div()
                        .flex()
                        .gap_1()
                        .items_center()
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .child(gpui_kit::component::input::Input::new(&self.resource_url)),
                        )
                        .child(
                            button("save-url", BtnVariant::Primary, BtnSize::Sm, cx)
                                .child(lucide("check").size_4())
                                .on_click(cx.listener(|ws, _, window, cx| {
                                    let s = ws.resource_url.read(cx).value().to_string();
                                    if let Some(owner) = ws.resource_target() {
                                        match Resource::paste(s, true) {
                                            Ok(r) => {
                                                ws.add_resources(owner, Ok(vec![r]), cx);
                                                ws.resources.entering_link = false;
                                                ws.resource_url.update(cx, |field, cx| field.set_value("", window, cx));
                                            }
                                            Err(e) => ws.show_toast(e.to_string(), ToastKind::Plain, cx),
                                        }
                                    }
                                })),
                        )
                        .child(
                            button("cancel-url", BtnVariant::Ghost, BtnSize::IconXs, cx)
                                .child(lucide("x").size_4())
                                .on_click(cx.listener(|ws, _, _, cx| {
                                    ws.resources.entering_link = false;
                                    cx.notify()
                                })),
                        ),
                )
            }
            if !search && let Some(service) = self.resources.cloud {
                panel = panel.child(self.cloud_picker(service, cx))
            }
            if !search {
                panel = panel.child(div().t_xs().text_color(t.muted_foreground).child(tr!(
                    "Hier ablegen · Dateien bis 8 MiB werden kopiert, Ordner verknüpft.",
                    "Drop here · Files up to 8 MiB are copied, folders linked."
                )))
            }
            for (owner, label, r) in rows {
                panel = panel.child(self.resource_row(owner, label, &r, cx))
            }
        }
        if open && let Some(owner) = target {
            return Some(
                panel
                    .id("resource-zone")
                    .on_drop(cx.listener(move |ws, paths: &ExternalPaths, _, cx| {
                        cx.stop_propagation();
                        ws.load_resources(owner.clone(), paths.paths().to_vec(), true, cx)
                    }))
                    .into_any_element(),
            );
        }
        Some(panel.into_any_element())
    }
    fn resource_row(&self, owner: Owner, label: String, r: &Resource, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let mut actions = vec![];
        let (icon, source) = match &r.content {
            Content::Web(url) => {
                let link = url.clone();
                let service = provider(url);
                let copy = url.clone();
                actions.push(MenuEntry::item("copy", tr!("Link kopieren", "Copy link"), move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                }));
                if service.is_some() {
                    actions.push(MenuEntry::item(
                        "external-link",
                        tr!("Im Browser öffnen", "Open in browser"),
                        move |_, cx| cx.open_url(&link),
                    ))
                }
                (
                    match service.as_deref() {
                        Some("Gmail" | "Outlook") => "mail",
                        Some("GitHub" | "GitLab") => "git-branch",
                        Some("OneDrive" | "SharePoint" | "Google Drive" | "Dropbox") => "cloud",
                        _ => "globe",
                    },
                    service.unwrap_or_default(),
                )
            }
            Content::Path { path, folder, .. } => {
                let p = PathBuf::from(path);
                let full = path.clone();
                actions.push(MenuEntry::item("copy", tr!("Pfad kopieren", "Copy path"), move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(full.clone()))
                }));
                actions.push(MenuEntry::item(
                    "folder",
                    tr!("Im Explorer anzeigen", "Show in Explorer"),
                    move |_, cx| cx.reveal_path(&p),
                ));
                (if *folder { "folder" } else { "file" }, path.clone())
            }
            Content::Elsewhere { device } => ("file", trf!("Datei liegt auf {device}", "File is on {device}")),
            Content::Stored { .. } => ("file", tr!("Noch nicht auf diesem Gerät", "Not on this device yet").to_string()),
            _ => {
                let file = r.clone();
                actions.push(MenuEntry::item(
                    "download",
                    tr!("Speichern unter …", "Save as …"),
                    move |_, cx| {
                        let name = Path::new(&file.name)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .filter(|s| !s.contains([':', '*', '?', '"', '<', '>', '|']))
                            .unwrap_or("resource.txt");
                        let rx = cx.prompt_for_new_path(&dirs::download_dir().unwrap_or_default(), Some(name));
                        let file = file.clone();
                        cx.spawn(async move |this, cx| {
                            if let Ok(Ok(Some(p))) = rx.await {
                                let res = file.bytes().and_then(|b| Ok(std::fs::write(p, b)?));
                                if let Err(e) = res {
                                    this.update(cx, |ws, cx| ws.show_toast(e.to_string(), ToastKind::Plain, cx)).ok();
                                }
                            }
                        })
                        .detach()
                    },
                ));
                (
                    if file_is_mail(&r.name) { "mail" } else { "file" },
                    tr!("Kopie", "Copy").to_string(),
                )
            }
        };
        if !matches!(r.content, Content::Web(_) | Content::Path { folder: true, .. } | Content::Elsewhere { .. } | Content::Stored { .. }) {
            let file = r.clone();
            actions.insert(0, MenuEntry::item("maximize-2", tr!("Groß öffnen", "Open large"), move |ws, cx| ws.open_resource_large(file.clone(), cx)));
        }
        let id = r.id.clone();
        actions.push(
            MenuEntry::item("trash", tr!("Entfernen", "Remove"), move |ws, cx| {
                ws.resources.preview = None;
                ws.commit_toast(
                    tr!("Ressource entfernt", "Resource removed"),
                    |d| {
                        if let Some(list) = owner.list(d) {
                            list.retain(|x| x.id != id)
                        }
                    },
                    cx,
                )
            })
            .destructive(),
        );
        let key = |s: &str| SharedString::from(format!("res-{s}-{}", r.id));
        let file = r.clone();
        let mut row = div().flex().flex_col().gap_2().border_t_1().border_color(t.border).pt_2().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(resource_icon(r, &source, icon))
                .child(
                    div()
                        .id(key("preview"))
                        .cursor_pointer()
                        .flex_1()
                        .min_w_0()
                        .child(div().t_sm().truncate().child(r.name.clone()))
                        .child(
                            div()
                                .t_xs()
                                .truncate()
                                .text_color(t.muted_foreground)
                                .child(format!("{source} · {label}")),
                        )
                        .on_click(cx.listener(move |ws, _, _, cx| ws.preview_resource(file.clone(), cx))),
                )
                .child(menu(
                    key("menu"),
                    button(key("options"), BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("ellipsis").size_4()),
                    actions,
                    rems(14.),
                    cx,
                )),
        );
        if self.resources.pending_preview.as_ref() == Some(&r.id) {
            row = row.child(div().t_xs().child(tr!("Vorschau wird geladen …", "Loading preview …")))
        }
        if let Some((id, text)) = &self.resources.preview
            && id == &r.id
        {
            let copy = text.clone();
            let chat = text.clone();
            let large = (r.name.clone(), text.clone());
            if text.chars().nth(4000).is_some() {
                row = row.child(div().t_xs().child(tr!(
                    "Vorschau gekürzt · Chat übernimmt bis zu 16.000 Zeichen",
                    "Preview shortened · Chat takes up to 16,000 characters"
                )))
            }
            row = row
                .child(
                    div()
                        .id(key("read"))
                        .max_h(rems(20.))
                        .overflow_y_scroll()
                        .mono()
                        .t_xs()
                        .p_2()
                        .rounded_md()
                        .bg(t.muted)
                        .child(highlight(text, 4000, &t)),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            button(key("large"), BtnVariant::Outline, BtnSize::Xs, cx)
                                .tip(tr!("In einem großen Fenster lesen", "Read in a large window"))
                                .child(lucide("maximize-2").size_3p5())
                                .child(tr!("Groß öffnen", "Open large"))
                                .on_click(cx.listener(move |ws, _, _, cx| {
                                    ws.resources.viewer = Some((large.0.clone(), large.1.clone(), true));
                                    cx.notify()
                                })),
                        )
                        .child(
                            button(key("copy"), BtnVariant::Outline, BtnSize::Xs, cx)
                                .child(tr!("Kopieren", "Copy"))
                                .on_click(
                                    cx.listener(move |_, _, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.to_string()))),
                                ),
                        )
                        .child(
                            button(key("chat"), BtnVariant::Outline, BtnSize::Xs, cx)
                                .child(tr!("Zum Chatentwurf", "To chat draft"))
                                .on_click(cx.listener(move |ws, _, window, cx| {
                                    let q = format!(
                                        "{}\n\n{}",
                                        ws.chat_composer.read(cx).value(),
                                        chat.chars().take(16000).collect::<String>()
                                    );
                                    ws.chat_composer.update(cx, |s, cx| s.set_value(q, window, cx));
                                    ws.chat_open = true;
                                    ws.clear_search(window, cx);
                                    cx.notify()
                                })),
                        ),
                );
        }
        row
    }
    /// Loads the preview (if it is not there yet) and shows it in the large viewer.
    fn open_resource_large(&mut self, r: Resource, cx: &mut Context<Self>) {
        if let Some((id, text)) = &self.resources.preview
            && *id == r.id
        {
            self.resources.viewer = Some((r.name.clone(), text.clone(), true));
            cx.notify();
            return;
        }
        self.resources.preview = None;
        self.load_preview(r, true, cx);
    }

    pub fn close_resource_viewer(&mut self, cx: &mut Context<Self>) {
        if self.resources.viewer.take().is_some() {
            cx.notify();
        }
    }

    pub fn resource_viewer_open(&self) -> bool {
        self.resources.viewer.is_some()
    }

    /// The large viewer: the whole text (up to 200,000 characters) in a window-sized card, wrap on or off.
    pub fn render_resource_viewer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (name, text, wrap) = self.resources.viewer.clone()?;
        let t = cx.tokens().clone();
        const MAX: usize = 200_000;
        let cut = text.chars().nth(MAX).is_some();
        let lines = text.lines().count();
        let copy = text.clone();
        let body = div()
            .mono()
            .t_px(13., 20.)
            .p_4()
            .map(|d| if wrap { d.flex_1().min_w_0() } else { d.whitespace_nowrap().flex_none() })
            .child(highlight(&text, MAX, &t));
        let card = div()
            .id("res-viewer")
            .occlude()
            .flex()
            .flex_col()
            .h(relative(0.88))
            .rounded(px(12.))
            .border_1()
            .border_color(modal_border(&t))
            .bg(t.popover)
            .shadow(modal_shadow(&t))
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_2p5()
                    .border_b_1()
                    .border_color(t.border)
                    .child(lucide("file-text").size_4().flex_shrink_0().text_color(t.muted_foreground))
                    .child(div().min_w_0().flex_1().truncate().t_sm().medium().child(name))
                    .child(div().flex_shrink_0().mono().t_xs().text_color(t.faint).child(if cut {
                        trf!("{lines} Zeilen · gekürzt", "{lines} lines · shortened")
                    } else {
                        trf!("{lines} Zeilen", "{lines} lines")
                    }))
                    .child(
                        button("res-viewer-wrap", if wrap { BtnVariant::Secondary } else { BtnVariant::GhostMuted }, BtnSize::Xs, cx)
                            .tip(tr!("Lange Zeilen umbrechen", "Wrap long lines"))
                            .child(lucide("wrap-text").size_3p5())
                            .child(tr!("Umbruch", "Wrap"))
                            .on_click(cx.listener(|ws, _, _, cx| {
                                if let Some(v) = ws.resources.viewer.as_mut() {
                                    v.2 = !v.2;
                                }
                                cx.notify()
                            })),
                    )
                    .child(
                        button("res-viewer-copy", BtnVariant::GhostMuted, BtnSize::Xs, cx)
                            .child(lucide("copy").size_3p5())
                            .child(tr!("Kopieren", "Copy"))
                            .on_click(cx.listener(move |ws, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy.to_string()));
                                ws.show_toast(tr!("Kopiert", "Copied"), ToastKind::Plain, cx)
                            })),
                    )
                    .child(
                        button("res-viewer-close", BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                            .tip(tr!("Schließen (Esc)", "Close (Esc)"))
                            .child(lucide("x").size_4())
                            .on_click(cx.listener(|ws, _, _, cx| ws.close_resource_viewer(cx))),
                    ),
            )
            .child(
                div()
                    .id("res-viewer-scroll")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_start()
                    .bg(t.muted)
                    .map(|d| if wrap { d.overflow_y_scroll() } else { d.overflow_scroll() })
                    .child(body),
            );
        Some(
            div()
                .id("res-viewer-dim")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., if t.dark { 0.5 } else { 0.22 }))
                .on_mouse_down(MouseButton::Left, cx.listener(|ws, _, _, cx| ws.close_resource_viewer(cx)))
                .child(pop_in(card, "res-viewer-pop", 64., 0.94))
                .into_any_element(),
        )
    }

    fn preview_resource(&mut self, r: Resource, cx: &mut Context<Self>) {
        if let Content::Path { folder: true, path, .. } = &r.content {
            cx.reveal_path(Path::new(path));
            return;
        }
        self.resources.pending_preview = None;
        if self.resources.preview.take().is_some_and(|(id, _)| id == r.id) {
            cx.notify();
            return;
        }
        self.load_preview(r, false, cx);
    }

    fn load_preview(&mut self, r: Resource, large: bool, cx: &mut Context<Self>) {
        self.resources.pending_large = large;
        self.resources.pending_preview = Some(r.id.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let id = r.id.clone();
            let r_name = r.name.clone();
            let (result, changed) = cx
                .background_spawn(async move {
                    let changed = matches!(&r.content,Content::Path{path,modified:Some(old),..} if modified(Path::new(path))!=Some(*old));
                    (r.preview(), changed)
                })
                .await;
            this.update(cx, |ws, cx| {
                if ws.resources.pending_preview.as_ref() != Some(&id) {
                    return;
                }
                ws.resources.pending_preview = None;
                match result {
                    Ok(text) => {
                        let text: std::sync::Arc<str> = text.into();
                        if std::mem::take(&mut ws.resources.pending_large) {
                            ws.resources.viewer = Some((r_name, text.clone(), true));
                        }
                        ws.resources.preview = Some((id, text));
                        if changed {
                            ws.show_toast(tr!("Seit Verknüpfung geändert", "Changed since linking"), ToastKind::Plain, cx)
                        }
                    }
                    Err(e) => ws.show_toast(e.to_string(), ToastKind::Plain, cx),
                }
                cx.notify()
            })
            .ok();
        })
        .detach()
    }
}

fn file_is_mail(name: &str) -> bool {
    let s = name.to_lowercase();
    s.ends_with(".msg") || s.ends_with(".eml")
}
fn highlight(text: &str, max_chars: usize, t: &crate::theme::Tokens) -> StyledText {
    let text: String = text.chars().take(max_chars).collect();
    let mut styles = vec![];
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let s = line.trim_start();
        let start = offset + line.len() - s.len();
        let token = s.split_whitespace().next().unwrap_or_default();
        let comment = s.starts_with('#') || s.starts_with("//");
        if comment
            || matches!(
                token,
                "FROM"
                    | "ARG"
                    | "ENV"
                    | "LABEL"
                    | "USER"
                    | "COPY"
                    | "WORKDIR"
                    | "ADD"
                    | "RUN"
                    | "EXPOSE"
                    | "CMD"
                    | "ENTRYPOINT"
                    | "VOLUME"
                    | "HEALTHCHECK"
                    | "SHELL"
                    | "STOPSIGNAL"
                    | "ONBUILD"
            )
            || token.ends_with(':')
        {
            let len = if comment { s.trim_end().len() } else { token.len() };
            styles.push((
                start..start + len,
                HighlightStyle {
                    color: Some(if comment { t.muted_foreground } else { t.ring }),
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..Default::default()
                },
            ))
        }
        offset += line.len()
    }
    StyledText::new(text).with_highlights(styles)
}
impl Workspace {
    fn cloud_picker(&self, service: Service, cx: &mut Context<Self>) -> Div {
        use gpui_kit::component::input::Input;
        let busy = self.resources.request.is_some();
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(brand(service.name(), "cloud"))
                    .child(div().flex_1().min_w_0().t_sm().child(service.name()))
                    .child(
                        button("close-cloud", BtnVariant::Ghost, BtnSize::IconXs, cx)
                            .child(lucide("x").size_4())
                            .on_click(cx.listener(move |ws, _, _, cx| {
                                ws.resources.cloud = None;
                                ws.resources.request = None;
                                ws.resources.results.clear();
                                cx.notify()
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.cloud_query)))
                    .child(
                        button("cloud-search", BtnVariant::Outline, BtnSize::Sm, cx)
                            .child(if busy { "…" } else { tr!("Anzeigen", "Show") })
                            .on_click(cx.listener(move |ws, _, _, cx| {
                                if busy {
                                    return;
                                }
                                let q = ws.cloud_query.read(cx).value().to_string();
                                let id = mindpalace_core::model::uid();
                                ws.resources.request = Some(id.clone());
                                ws.resources.results.clear();
                                cx.notify();
                                cx.spawn(async move |this, cx| {
                                    let result = cx.background_spawn(async move { service.search(&q) }).await;
                                    this.update(cx, |ws, cx| {
                                        if ws.resources.request.as_ref() != Some(&id) {
                                            return;
                                        }
                                        ws.resources.request = None;
                                        match result {
                                            Ok(rows) if rows.is_empty() => {
                                                ws.show_toast(tr!("Keine Treffer", "No results"), ToastKind::Plain, cx)
                                            }
                                            Ok(rows) => ws.resources.results = rows,
                                            Err(e) => ws.show_toast(e.to_string(), ToastKind::Plain, cx),
                                        }
                                        cx.notify()
                                    })
                                    .ok();
                                })
                                .detach()
                            })),
                    ),
            );
        panel = panel.child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .child(div().min_w_0().flex_1().t_xs().child(self.connection_label(service)))
                .child(self.login_button(service, cx)),
        );
        if self.resources.results.is_empty() && !busy {
            panel = panel.child(div().t_xs().child(tr!(
                "Leer lassen für die Übersicht oder Suchbegriff eingeben.",
                "Leave empty to browse or enter a search term."
            )))
        }
        for r in &self.resources.results {
            let r = r.clone();
            panel = panel.child(
                button(SharedString::from(format!("choose-{}", r.id)), BtnVariant::Ghost, BtnSize::Sm, cx)
                    .justify_start()
                    .child(resource_icon(&r, service.name(), "cloud"))
                    .child(div().flex_1().truncate().child(r.name.clone()))
                    .child(lucide("plus").size_4())
                    .on_click(cx.listener(move |ws, _, _, cx| {
                        if let Some(owner) = ws.resource_target() {
                            ws.add_resources(owner, Ok(vec![r.clone()]), cx);
                            ws.resources.results.clear();
                            ws.resources.cloud = None;
                            cx.notify()
                        }
                    })),
            )
        }
        panel
    }
}

// Detect known sync roots once, without traversing or downloading their contents.
fn sync_roots() -> &'static [(String, PathBuf)] {
    static ROOTS: std::sync::OnceLock<Vec<(String, PathBuf)>> = std::sync::OnceLock::new();
    ROOTS.get_or_init(|| {
        let mut roots = Vec::new();
        for var in ["OneDrive", "OneDriveCommercial", "OneDriveConsumer"] {
            if let Some(p) = std::env::var_os(var).map(PathBuf::from)
                && p.is_dir()
                && !roots.iter().any(|(_, path)| *path == p)
            {
                roots.push((format!("OneDrive · {}", p.file_name().unwrap_or_default().to_string_lossy()), p))
            }
        }
        if let Some(home) = dirs::home_dir() {
            for folder in ["Dropbox", "Google Drive", "Nextcloud", "iCloudDrive", "SynologyDrive", "Box"] {
                let p = home.join(folder);
                if p.is_dir() {
                    roots.push((folder.into(), p))
                }
            }
        }
        roots
    })
}

pub fn brand(label: &str, fallback: &str) -> AnyElement {
    let name = label.split(" · ").next().unwrap_or(label);
    let (key, bytes): (&str, &[u8]) = match name {
        "SharePoint" => ("sharepoint", include_bytes!("../assets/brand/sharepoint.svg")),
        "OneDrive" | "OneDrive / SharePoint" => ("onedrive", include_bytes!("../assets/brand/onedrive.svg")),
        "GitHub" => ("github", include_bytes!("../assets/brand/github.svg")),
        "GitLab" => ("gitlab", include_bytes!("../assets/brand/gitlab.svg")),
        "Gmail" => ("gmail", include_bytes!("../assets/brand/gmail.svg")),
        "Google Drive" | "Google Docs" => ("drive", include_bytes!("../assets/brand/drive.svg")),
        "Outlook" => ("outlook", include_bytes!("../assets/brand/outlook.svg")),
        "Teams" => ("teams", include_bytes!("../assets/brand/teams.svg")),
        "Dropbox" => ("dropbox", include_bytes!("../assets/brand/dropbox.svg")),
        "Word" => ("word", include_bytes!("../assets/brand/word.svg")),
        "Excel" => ("excel", include_bytes!("../assets/brand/excel.svg")),
        "PDF" => ("pdf", include_bytes!("../assets/brand/pdf.svg")),
        "Docker" => ("docker", include_bytes!("../assets/brand/docker.svg")),
        _ => return lucide(fallback).size_4().flex_shrink_0().into_any_element(),
    };
    type Cached = std::sync::Arc<Image>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<&'static str, Cached>>> = std::sync::OnceLock::new();
    let icon = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .entry(key)
        .or_insert_with(|| Cached::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec())))
        .clone();
    div()
        .size_5()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .when(key == "github", |d| d.bg(rgb(0xffffff)).rounded_full())
        .child(img(icon).size_4())
        .into_any_element()
}
fn resource_icon(r: &Resource, source: &str, fallback: &str) -> AnyElement {
    let mut name = r.name.to_lowercase();
    if let Content::Web(url) = &r.content {
        if matches!(source, "Outlook" | "Gmail" | "Teams") {
            return brand(source, fallback);
        }
        if url == &r.name {
            name = url
                .split(['?', '#'])
                .next()
                .unwrap_or("")
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_lowercase();
        }
        if !crate::file_icons::known(&name) {
            return brand(source, fallback);
        }
    }
    let provider = match &r.content {
        Content::Path { path, .. } => sync_roots()
            .iter()
            .find(|(_, root)| Path::new(path).starts_with(root))
            .map(|(name, _)| name.as_str()),
        Content::Web(_) => Some(source),
        _ => None,
    };
    let folder = matches!(r.content, Content::Path { folder: true, .. });
    let ext = name.rsplit('.').next().unwrap_or("");
    let file = match ext {
        "msg" | "eml" if !folder => brand("Outlook", fallback),
        "doc" | "docx" if !folder => brand("Word", fallback),
        "xlsx" | "xls" if !folder => brand("Excel", fallback),
        "pdf" if !folder => brand("PDF", fallback),
        _ if !folder && (name.starts_with("dockerfile") || name.starts_with("docker-compose")) => brand("Docker", fallback),
        _ => crate::file_icons::icon(&name, folder),
    };
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_1()
        .children(provider.map(|label| brand(label, "cloud")))
        .child(file)
        .into_any_element()
}

#[derive(Default)]
pub struct Connections {
    busy: Option<Service>,
    status: Vec<(Service, Result<Login, String>)>,
}
impl Workspace {
    fn login_button(&self, s: Service, cx: &mut Context<Self>) -> AnyElement {
        let status = self
            .connections
            .status
            .iter()
            .find(|(service, _)| *service == s)
            .map(|(_, msg)| msg);
        let install = matches!(status, Some(Ok(Login::Install)));
        let title = if self.connections.busy == Some(s) {
            "…"
        } else if install {
            tr!("Installieren & anmelden", "Install & sign in")
        } else if matches!(status, Some(Ok(Login::Account(_)))) {
            tr!("Prüfen", "Check")
        } else {
            tr!("Anmelden", "Sign in")
        };
        button(SharedString::from(format!("connect-{s:?}")), BtnVariant::Outline, BtnSize::Sm, cx)
            .child(title)
            .on_click(cx.listener(move |ws, _, _, cx| {
                if ws.connections.busy.is_some() {
                    return;
                }
                ws.connections.busy = Some(s);
                cx.notify();
                cx.spawn(async move |this, cx| {
                    let (send, recv) = std::sync::mpsc::channel();
                    let job = cx.background_spawn(async move { s.connect(install, send) });
                    loop {
                        match recv.try_recv() {
                            Ok(prompt) => {
                                this.update(cx, |ws, cx| {
                                    if let Some(code) = &prompt.code {
                                        cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                                        ws.show_toast(
                                            format!(
                                                "{} {code} · {}",
                                                tr!("Code", "Code"),
                                                tr!(
                                                    "in die Zwischenablage kopiert – im Browser einfügen",
                                                    "copied to clipboard – paste it in the browser"
                                                )
                                            ),
                                            ToastKind::Plain,
                                            cx,
                                        );
                                    }
                                    cx.open_url(&prompt.url)
                                })
                                .ok();
                                break;
                            }
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                            Err(_) => cx.background_executor().timer(std::time::Duration::from_millis(150)).await,
                        }
                    }
                    let result = job.await.map_err(|e| e.to_string());
                    this.update(cx, |ws, cx| {
                        ws.connections.busy = None;
                        ws.connections.status.retain(|(service, _)| *service != s);
                        ws.connections.status.push((s, result));
                        ws.show_toast(ws.connection_label(s), ToastKind::Plain, cx);
                        cx.notify()
                    })
                    .ok();
                })
                .detach()
            }))
            .into_any_element()
    }
    fn connection_label(&self, s: Service) -> String {
        match self.connections.status.iter().find(|(svc, _)| *svc == s).map(|(_, msg)| msg) {
            Some(Ok(Login::Install)) => format!("{} · {}", s.tool(), tr!("Installation erforderlich", "Installation required")),
            Some(Ok(Login::Account(account))) => format!("✓ {account}"),
            Some(Err(e)) => e.clone(),
            None => s.tool().into(),
        }
    }
    pub fn integration_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        SERVICES
            .into_iter()
            .map(|s| {
                let description = if self.connections.busy == Some(s) {
                    if s == Service::GitHub {
                        tr!(
                            "Gerätecode aus der Zwischenablage im Browser einfügen",
                            "Paste the device code from the clipboard into the browser"
                        )
                    } else {
                        tr!("Anmeldung beim Anbieter abschließen …", "Finish signing in with the provider …")
                    }
                    .to_string()
                } else {
                    self.connection_label(s)
                };
                crate::settings_view::setting_row(
                    div().flex().items_center().gap_2().child(brand(s.name(), "cloud")).child(s.name()),
                    Some(description),
                    None,
                    Some(self.login_button(s, cx)),
                    &t,
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod brand_tests {
    #[test]
    fn embedded_service_icons_render() {
        for bytes in [
            include_bytes!("../assets/brand/github.svg").as_slice(),
            include_bytes!("../assets/brand/gitlab.svg").as_slice(),
            include_bytes!("../assets/brand/onedrive.svg").as_slice(),
            include_bytes!("../assets/brand/sharepoint.svg").as_slice(),
            include_bytes!("../assets/brand/gmail.svg").as_slice(),
            include_bytes!("../assets/brand/outlook.svg").as_slice(),
            include_bytes!("../assets/brand/drive.svg").as_slice(),
            include_bytes!("../assets/brand/docker.svg").as_slice(),
            include_bytes!("../assets/brand/teams.svg").as_slice(),
            include_bytes!("../assets/brand/dropbox.svg").as_slice(),
            include_bytes!("../assets/brand/pdf.svg").as_slice(),
            include_bytes!("../assets/brand/word.svg").as_slice(),
            include_bytes!("../assets/brand/excel.svg").as_slice(),
        ] {
            let tree = resvg::usvg::Tree::from_data(bytes, &Default::default()).unwrap();
            assert!(!tree.root().children().is_empty());
        }
    }
}
