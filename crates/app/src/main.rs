#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Mindpalace – native app (GPUI). Being rebuilt to look exactly like the Electron version.

#[macro_use(tr, trf)]
extern crate mindpalace_core;

mod actions;
mod appearance;
mod assets;
mod backup_ui;
mod chat;
mod cli_ui;
mod import_dialog;
mod share;
mod datepicker;
mod devices_ui;
mod dictation;
mod dotscope;
mod dnd;
mod draft_form;
mod editor;
mod entries;
mod fold;
mod file_icons;
mod folder_row;
mod hints_ui;
mod history;
mod hotkey;
mod icon_picker;
mod instance;
mod lazy_rows;
mod main_view;
mod mention;
mod notify;
mod onboarding;
mod quick_capture;
mod reminders_ui;
mod resources;
mod palette;
mod people;
mod person_editor;
mod providers_page;
mod settings_search;
mod settings_view;
mod setup;
mod select;
mod sidebar;
mod smooth_scroll;
mod summary;
mod state;
mod subtasks;
mod theme;
mod topics;
mod ui;
mod updater_ui;
mod usage_history_view;
mod usage_page;
mod workspace;

use gpui_kit::*;
use std::borrow::Cow;
use std::time::Instant;

/// Root font size of the Electron app (interface size "17").
pub const REM: f32 = 17.;

/// Kit, fonts, colours and root font size: what every window of the app needs.
fn init_ui(cx: &mut App) {
    gpui_kit::init(cx);
    cx.text_system()
        .add_fonts(vec![
            Cow::Borrowed(include_bytes!("../assets/fonts/FunnelSans.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../assets/fonts/Outfit.ttf").as_slice()),
            // Geist Mono (OFL) for numbers, labels and key hints
            Cow::Borrowed(include_bytes!("../assets/fonts/GeistMono-Regular.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../assets/fonts/GeistMono-Medium.ttf").as_slice()),
        ])
        .expect("fonts");
    let mut settings = mindpalace_core::settings::Settings::load();
    let forced = std::env::var("MINDPALACE_DEBUG_LANG").ok().and_then(|l| mindpalace_core::i18n::Lang::parse(&l)); // screenshots
    mindpalace_core::i18n::set_lang(forced.unwrap_or_else(|| settings.language()));
    if let Ok(m) = std::env::var("MINDPALACE_DEBUG_THEME") {
        settings.set("/theme", serde_json::json!(m)); // in memory only
    }
    theme::install(theme::Tokens::for_settings(&settings, cx.window_appearance()), cx);
    // gpui-kit's Root sets the window's rem size from its theme on every frame.
    {
        let kit = gpui_kit::component::Theme::global_mut(cx);
        kit.font_size = px(REM);
        kit.font_family = "Funnel Sans".into();
    }
}

fn main() {
    let started = Instant::now();
    // run by the installer to draw its window; never touches a running app or its settings
    if let Some(args) = setup::args() {
        gpui_kit::application().with_assets(assets::AppAssets).run(move |cx| {
            init_ui(cx);
            setup::open(args, cx);
        });
        return;
    }
    // a second launch of the installed app hands over to the running one
    let link = std::env::args().nth(1).filter(|a| a.starts_with("mindpalace:"));
    let handover = match instance::claim(link.as_deref()) {
        Ok(None) => return,
        Ok(Some(rx)) => Some(rx),
        Err(()) => None,
    };
    notify::init();
    gpui_kit::application().with_assets(assets::AppAssets).run(move |cx| {
        init_ui(cx);
        updater_ui::init(cx);
        {
            let prefs = state::UiPrefs::load();
            appearance::apply_ui_size(prefs.ui_size, cx);
            dotscope::set_enabled(prefs.dot_style);
        }
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, {
                // MINDPALACE_DEBUG_SIZE="1700x950" for layout comparisons
                let (w, h) = std::env::var("MINDPALACE_DEBUG_SIZE")
                    .ok()
                    .and_then(|v| v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))))
                    .unwrap_or((1200., 800.));
                size(px(w), px(h))
            }, cx)),
            titlebar: Some(TitlebarOptions { title: Some("Mindpalace".into()), appears_transparent: true, traffic_light_position: None }),
            window_min_size: Some(size(px(480.), px(420.))),
            ..Default::default()
        };
        let opened = gpui_kit::open_window(opts, cx, move |window, cx| {
            let view = cx.new(|cx| workspace::Workspace::new(window, cx));
            eprintln!("[startup] window ready after {} ms", started.elapsed().as_millis());
            view
        });
        cx.spawn(async move |cx| {
            let Ok((main, view)) = opened.await else { return };
            if let Some(link) = link {
                cx.update(|cx| view.update(cx, |ws, cx| ws.receive_link(&link, cx)));
            }
            let Some(rx) = handover else { return };
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
                for req in rx.try_iter() {
                    cx.update(|cx| match req {
                        instance::Request::Share(link) => {
                            let _ = cx.update_window(main, |_, w, _| w.activate_window());
                            view.update(cx, |ws, cx| ws.receive_link(&link, cx));
                        }
                        instance::Request::Quick => quick_capture::toggle(cx),
                        instance::Request::Show => {
                            let _ = cx.update_window(main, |_, w, _| w.activate_window());
                        }
                    });
                }
            }
        })
        .detach();
    });
}
