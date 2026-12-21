use crate::{
    history::ToastKind,
    select::{MenuEntry, menu},
    state::Selection,
    theme::ActiveTokens as _,
    ui::*,
    workspace::Workspace,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use mindpalace_core::cloud::{SERVICES, Service};
use mindpalace_core::{
    model::MindpalaceData,
    resources::{Content, Resource, modified, provider},
};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Panel {
    open: bool,
    search_collapsed: bool,
    cloud: Option<Service>,
    request: Option<String>,
    results: Vec<Resource>,
    entry: Option<String>,
    preview: Option<(String, std::sync::Arc<str>)>,
    pending_preview: Option<String>,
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
        self.main_rows.scroll_to_top();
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
            let target = owner.clone();
            items.push(MenuEntry::item("cloud", label, move |ws, cx| {
                ws.load_resources(target.clone(), vec![path.clone()], false, cx)
            }))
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
            tr!("Online suchen", "Search online"),
            SERVICES
                .into_iter()
                .map(|service| {
                    MenuEntry::item("search", service.name(), move |ws, cx| {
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
                .child(lucide(icon).size_4())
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
        if let Some((id, text)) = &self.resources.preview
            && id == &r.id
        {
            let copy = text.clone();
            let chat = text.clone();
            if text.chars().nth(4000).is_some() {
                row = row.child(div().t_xs().child(tr!(
                    "Vorschau gekürzt · Chat übernimmt bis zu 16.000 Zeichen",
                    "Preview shortened · Chat takes up to 16,000 characters"
                )))
            }
            row = row
                .child(div().mono().t_xs().p_2().rounded_md().bg(t.muted).child(highlight(text, &t)))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            button(key("copy"), BtnVariant::Outline, BtnSize::Xs, cx)
                                .child(tr!("Kopieren", "Copy"))
                                .on_click(
                                    cx.listener(move |_, _, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.to_string()))),
                                ),
                        )
                        .child(
                            button(key("chat"), BtnVariant::Outline, BtnSize::Xs, cx)
                                .child(tr!("In Chatentwurf einfügen", "Insert into chat draft"))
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
        self.resources.pending_preview = Some(r.id.clone());
        cx.spawn(async move |this, cx| {
            let id = r.id.clone();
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
                        ws.resources.preview = Some((id, text.into()));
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
fn highlight(text: &str, t: &crate::theme::Tokens) -> StyledText {
    let text: String = text.chars().take(4000).collect();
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
                    .child(div().flex_1().t_sm().child(format!("{} · {}", service.name(), service.tool())))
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
                            .child(if busy { "…" } else { tr!("Suchen", "Search") })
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
        for r in &self.resources.results {
            let r = r.clone();
            panel = panel.child(
                button(SharedString::from(format!("choose-{}", r.id)), BtnVariant::Ghost, BtnSize::Sm, cx)
                    .justify_start()
                    .child(lucide("plus").size_4())
                    .child(div().truncate().child(r.name.clone()))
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

pub fn integration_rows(cx: &mut Context<Workspace>) -> Vec<AnyElement> {
    let t = cx.tokens().clone();
    [
        (
            "OneDrive · SharePoint · Outlook",
            "Microsoft.Graph.Authentication · Windows SSO",
            "https://learn.microsoft.com/powershell/microsoftgraph/installation",
        ),
        (
            "Google Drive · Gmail",
            "Google Workspace CLI · gws auth login",
            "https://github.com/googleworkspace/cli",
        ),
        ("GitHub", "GitHub CLI · gh auth login", "https://cli.github.com/"),
        ("GitLab", "GitLab CLI · glab auth login", "https://docs.gitlab.com/cli/"),
        (
            "Dropbox · Nextcloud · iCloud",
            tr!("Lokaler Sync-Ordner oder Link", "Local sync folder or link"),
            "",
        ),
    ]
    .into_iter()
    .map(|(name, description, url)| {
        crate::settings_view::setting_row(
            name,
            Some(description.to_string()),
            None,
            (!url.is_empty()).then(|| {
                button(SharedString::from(format!("setup-{name}")), BtnVariant::Outline, BtnSize::Sm, cx)
                    .child(tr!("Anleitung", "Guide"))
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(url)))
                    .into_any_element()
            }),
            &t,
        )
    })
    .collect()
}
