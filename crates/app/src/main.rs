//! Mindpalace – native app (GPUI). Being rebuilt to look exactly like the Electron version.

mod actions;
mod appearance;
mod assets;
mod chat;
mod datepicker;
mod dotscope;
mod dnd;
mod editor;
mod entries;
mod history;
mod main_view;
mod onboarding;
mod palette;
mod people;
mod person_editor;
mod providers_page;
mod settings_view;
mod select;
mod sidebar;
mod summary;
mod state;
mod theme;
mod topics;
mod ui;
mod updater_ui;
mod usage_page;
mod workspace;

use gpui_kit::*;
use std::borrow::Cow;
use std::time::Instant;

/// Root font size of the Electron app (interface size "17").
pub const REM: f32 = 17.;

fn main() {
    let started = Instant::now();
    gpui_kit::application().with_assets(assets::AppAssets).run(move |cx| {
        gpui_kit::init(cx);
        cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/fonts/FunnelSans.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/Outfit.ttf").as_slice()),
            ])
            .expect("fonts");
        let settings = mindpalace_core::settings::Settings::load();
        let mut settings = settings;
        if let Ok(m) = std::env::var("MINDPALACE_DEBUG_THEME") {
            settings.set("/theme", serde_json::json!(m)); // in memory only
        }
        cx.set_global(theme::Tokens::for_settings(&settings, cx.window_appearance()));
        updater_ui::init(cx);
        // gpui-kit's Root sets the window's rem size from its theme on every frame.
        {
            let kit = gpui_kit::component::Theme::global_mut(cx);
            kit.font_size = px(REM);
            kit.font_family = "Funnel Sans".into();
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
        gpui_kit::open_window(opts, cx, move |window, cx| {
            let view = cx.new(|cx| workspace::Workspace::new(window, cx));
            eprintln!("[startup] window ready after {} ms", started.elapsed().as_millis());
            view
        })
        .detach_and_log_err(cx);
    });
}
