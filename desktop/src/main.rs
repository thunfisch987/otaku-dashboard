#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod app;
mod core;
mod pages;
mod ui;

use std::borrow::Cow;
use std::path::Path;

use gpui::{
    App, AppContext, Bounds, QuitMode, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use gpui_kit as gpui;

use crate::app::AppRoot;
use crate::core::config::{
    Config, ENV_FILE_NAMES, default_config_dir, env_config_dir, env_search_dirs,
};

fn load_env_dir(dir: &Path) {
    for name in ENV_FILE_NAMES {
        let candidate = dir.join(name);
        if candidate.is_file() {
            // dotenvy preserves real environment variables that are already set.
            let _ = dotenvy::from_path(&candidate);
        }
    }
}

fn load_env_files() {
    // Real environment variables win over files. Release (installed) builds
    // only read the per-user config directory and portable locations next to
    // the executable. Debug builds also read the current working directory
    // and its parents first, preserving the development checkout flow.
    let include_cwd = cfg!(debug_assertions);
    if include_cwd {
        let _ = dotenvy::dotenv();
    }
    let exe = std::env::current_exe().ok();
    let config_dir = env_config_dir();
    for dir in env_search_dirs(config_dir.as_deref(), exe.as_deref(), include_cwd) {
        load_env_dir(&dir);
    }
}

#[cfg(target_os = "windows")]
fn report_config_error(message: &str, config_dir: &Path) {
    use std::io::Write as _;
    use std::ptr;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            hwnd: *mut std::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            box_type: u32,
        ) -> i32;
    }

    let body = format!(
        "Configuration error: {message}\n\nPlace otaku-dashboard.env (see otaku-dashboard.env.example) in {} or set CONVEX_URL and CONVEX_SITE_URL, then start again.",
        config_dir.display()
    );
    let text: Vec<u16> = body.encode_utf16().chain(Some(0)).collect();
    let caption: Vec<u16> = "Otaku Dashboard".encode_utf16().chain(Some(0)).collect();
    // Also write to stderr for terminal launches without panicking when no console is attached.
    let _ = writeln!(std::io::stderr(), "{body}");
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            0x0000_0010, // MB_ICONERROR
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn report_config_error(message: &str, config_dir: &Path) {
    eprintln!("Configuration error: {message}");
    eprintln!(
        "Place otaku-dashboard.env (see otaku-dashboard.env.example) in {} or set CONVEX_URL and CONVEX_SITE_URL, then start again.",
        config_dir.display()
    );
}

fn main() {
    load_env_files();
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => {
            report_config_error(&message, &default_config_dir());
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
                Cow::Borrowed(include_bytes!("../assets/fonts/Anton-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/Barlow-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/Barlow-Medium.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/Barlow-SemiBold.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/Barlow-Bold.ttf").as_slice()),
                Cow::Borrowed(
                    include_bytes!("../assets/fonts/BarlowCondensed-SemiBold.ttf").as_slice(),
                ),
                Cow::Borrowed(
                    include_bytes!("../assets/fonts/BarlowCondensed-Bold.ttf").as_slice(),
                ),
            ]) {
                eprintln!("Warning: could not load bundled fonts: {error:#}");
            }
            // Initializes GPUI Kit Base + Component (theme, root, inputs, dialogs,
            // notifications, tables, …). Must run before opening the window.
            gpui::init(cx);
            // Load the persisted theme and mode, then align Kit's semantic
            // palette and fonts with it.
            crate::ui::theme::install(cx, &config.config_dir);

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
