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
fn config_error_body(message: &str, config_dir: &Path) -> String {
    format!(
        "Configuration error: {message}\n\n{}",
        config_error_hint(config_dir)
    )
}

fn config_error_hint(config_dir: &Path) -> String {
    format!(
        "Check otaku-dashboard.env (see otaku-dashboard.env.example) in {} and fix or remove the invalid setting; CONVEX_SITE_URL is derived from a .convex.cloud CONVEX_URL when unset, then start again.",
        config_dir.display()
    )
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

    let body = config_error_body(message, config_dir);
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

/// A graphical session needs a display name in the environment; without one,
/// opening a window would either start headless or block a terminal/CI launch.
#[cfg(not(target_os = "windows"))]
fn has_graphical_session(
    wayland_display: Option<&std::ffi::OsStr>,
    display: Option<&std::ffi::OsStr>,
) -> bool {
    [wayland_display, display]
        .into_iter()
        .flatten()
        .any(|value| !value.is_empty())
}

#[cfg(not(target_os = "windows"))]
const ERROR_WINDOW_UNAVAILABLE: &str = "Could not open the configuration error window; see the message above and start again from a terminal if needed.";

#[cfg(not(target_os = "windows"))]
fn report_config_error(message: &str, config_dir: &Path) {
    // Always write to stderr for terminal launches and headless fallback.
    eprintln!("Configuration error: {message}");
    eprintln!("{}", config_error_hint(config_dir));
    let wayland = std::env::var_os("WAYLAND_DISPLAY");
    let x11 = std::env::var_os("DISPLAY");
    if std::env::var_os("GPUI_HEADLESS").is_some()
        || !has_graphical_session(wayland.as_deref(), x11.as_deref())
    {
        return;
    }
    // GPUI panics if the display environment names an unreachable server; keep
    // the stderr message as the fallback instead of aborting or wedging.
    let shown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        show_config_error_window(message, config_dir);
    }));
    if shown.is_err() {
        eprintln!("{ERROR_WINDOW_UNAVAILABLE}");
    }
}

#[cfg(not(target_os = "windows"))]
struct ConfigErrorView {
    message: String,
    hint: String,
}

#[cfg(not(target_os = "windows"))]
impl gpui::Render for ConfigErrorView {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui_kit::prelude::*;
        use gpui_kit::{div, px};

        use crate::ui::theme::{ink, muted, paper, red, sans};
        use crate::ui::widgets::{BtnSize, banner, bold_text, mono_text, primary_button, ticket};

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(paper())
            .p(px(24.))
            .font_family(sans())
            .text_color(ink())
            .child(
                ticket()
                    .w_full()
                    .max_w(px(660.))
                    .p(px(28.))
                    .gap(px(14.))
                    .child(mono_text("STARTUP CONFIGURATION", 12., red()))
                    .child(bold_text("Configuration error", 28., ink()))
                    .child(banner("error", &self.message, Some(&self.hint)))
                    .child(mono_text(
                        "The app will close after you dismiss this window.",
                        12.,
                        muted(),
                    ))
                    .child(
                        div().flex().justify_end().child(
                            primary_button("config-error-close", "Close", BtnSize::Md, cx)
                                .on_click(cx.listener(|_, _, window, _| window.remove_window())),
                        ),
                    ),
            )
    }
}

#[cfg(not(target_os = "windows"))]
fn show_config_error_window(message: &str, config_dir: &Path) {
    let view = ConfigErrorView {
        message: message.to_string(),
        hint: config_error_hint(config_dir),
    };
    let config_dir = config_dir.to_path_buf();
    gpui::application()
        .with_assets(gpui::assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            install_fonts(cx);
            gpui::init(cx);
            crate::ui::theme::install(cx, &config_dir);
            let bounds = Bounds::centered(None, size(px(720.), px(420.)), cx);
            let task = gpui::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(560.), px(320.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Otaku Dashboard".into()),
                        ..Default::default()
                    }),
                    app_id: Some("otaku-dashboard".into()),
                    ..Default::default()
                },
                cx,
                move |_window, cx| cx.new(|_| view),
            );
            cx.spawn(async move |cx| {
                if task.await.is_err() {
                    eprintln!("{ERROR_WINDOW_UNAVAILABLE}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}

fn install_fonts(cx: &mut App) {
    if let Err(error) = cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/BricolageGrotesque.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/DMMono-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/DMMono-Medium.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Anton-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Barlow-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Barlow-Medium.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Barlow-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/Barlow-Bold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/BarlowCondensed-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/BarlowCondensed-Bold.ttf").as_slice()),
    ]) {
        eprintln!("Warning: could not load bundled fonts: {error:#}");
    }
}

#[cfg(all(test, not(target_os = "windows")))]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn graphical_session_requires_display_variables() {
        assert!(!has_graphical_session(None, None));
        assert!(!has_graphical_session(
            Some(OsStr::new("")),
            Some(OsStr::new(""))
        ));
        assert!(has_graphical_session(Some(OsStr::new("wayland-1")), None));
        assert!(has_graphical_session(None, Some(OsStr::new(":0"))));
    }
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
            install_fonts(cx);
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
