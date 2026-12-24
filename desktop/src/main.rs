mod app;
mod core;
mod pages;
mod ui;

use std::borrow::Cow;
use std::path::PathBuf;

use gpui::{
    App, AppContext, Bounds, QuitMode, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use gpui_kit as gpui;

use crate::app::AppRoot;
use crate::core::config::Config;

fn load_env_files() {
    // Current working directory first, then next to the executable.
    let _ = dotenvy::dotenv();
    if std::env::var("CONVEX_URL").is_ok() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(PathBuf::from);
        for _ in 0..3 {
            let Some(current) = dir else { break };
            for name in [".env", ".env.local", "otaku-dashboard.env"] {
                let candidate = current.join(name);
                if candidate.is_file() {
                    let _ = dotenvy::from_path(&candidate);
                    if std::env::var("CONVEX_URL").is_ok() {
                        return;
                    }
                }
            }
            dir = current.parent().map(PathBuf::from);
        }
    }
}

fn main() {
    load_env_files();
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("Configuration error: {message}");
            eprintln!(
                "Create a .env in the project directory (or next to the app) or run scripts/sync-env.sh, then start again."
            );
            std::process::exit(2);
        }
    };

    gpui::application()
        .with_assets(gpui::assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            if let Err(error) = cx.text_system().add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/fonts/BricolageGrotesque.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/DMMono-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/DMMono-Medium.ttf").as_slice()),
            ]) {
                eprintln!("Warning: could not load bundled fonts: {error:#}");
            }
            // Initializes GPUI Kit Base + Component (theme, root, inputs, dialogs,
            // notifications, tables, …). Must run before opening the window.
            gpui::init(cx);
            // Align Kit's semantic palette and fonts with the ledger theme.
            crate::ui::theme::install(cx);

            let bounds = Bounds::centered(None, size(px(1320.), px(720.)), cx);
            let config_for_window = config.clone();
            gpui::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(1120.), px(640.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Otaku Dashboard".into()),
                        ..Default::default()
                    }),
                    app_id: Some("otaku-dashboard".into()),
                    ..Default::default()
                },
                cx,
                move |window, cx| cx.new(|cx| AppRoot::new(config_for_window, window, cx)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
