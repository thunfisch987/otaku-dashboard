use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use gpui_kit::component::{Edges, Theme, ThemeColor, ThemeMode};
use gpui_kit::{Anchor, BoxShadow, FontWeight, Pixels, Rgba, WindowAppearance, px};

use crate::ui::tokens::{self, Fonts, Palette, Shape, ThemeMeta};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeId {
    Ticket,
    PhantomBold,
    PhantomCalm,
    NuxtDefault,
}

impl ThemeId {
    pub const ALL: [ThemeId; 4] = [
        ThemeId::Ticket,
        ThemeId::PhantomBold,
        ThemeId::PhantomCalm,
        ThemeId::NuxtDefault,
    ];

    pub fn key(self) -> &'static str {
        self.meta().key
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.key() == key)
    }

    pub fn label(self) -> &'static str {
        self.meta().label
    }

    pub fn description(self) -> &'static str {
        self.meta().description
    }

    pub fn swatches(self) -> [u32; 4] {
        self.meta().swatches
    }

    fn meta(self) -> &'static ThemeMeta {
        match self {
            ThemeId::Ticket => &tokens::TICKET_META,
            ThemeId::PhantomBold => &tokens::PHANTOM_BOLD_META,
            ThemeId::PhantomCalm => &tokens::PHANTOM_CALM_META,
            ThemeId::NuxtDefault => &tokens::NUXT_META,
        }
    }

    fn light(self) -> &'static Palette {
        match self {
            ThemeId::Ticket => &tokens::TICKET_LIGHT,
            ThemeId::PhantomBold => &tokens::PHANTOM_BOLD_LIGHT,
            ThemeId::PhantomCalm => &tokens::PHANTOM_CALM_LIGHT,
            ThemeId::NuxtDefault => &tokens::NUXT_LIGHT,
        }
    }

    fn dark(self) -> &'static Palette {
        match self {
            ThemeId::Ticket => &tokens::TICKET_DARK,
            ThemeId::PhantomBold => &tokens::PHANTOM_BOLD_DARK,
            ThemeId::PhantomCalm => &tokens::PHANTOM_CALM_DARK,
            ThemeId::NuxtDefault => &tokens::NUXT_DARK,
        }
    }

    fn fonts(self) -> &'static Fonts {
        match self {
            ThemeId::Ticket => &tokens::TICKET_FONTS,
            ThemeId::PhantomBold => &tokens::PHANTOM_BOLD_FONTS,
            ThemeId::PhantomCalm => &tokens::PHANTOM_CALM_FONTS,
            ThemeId::NuxtDefault => &tokens::NUXT_FONTS,
        }
    }

    fn shape(self) -> &'static Shape {
        match self {
            ThemeId::Ticket => &tokens::TICKET_SHAPE,
            ThemeId::PhantomBold => &tokens::PHANTOM_BOLD_SHAPE,
            ThemeId::PhantomCalm => &tokens::PHANTOM_CALM_SHAPE,
            ThemeId::NuxtDefault => &tokens::NUXT_SHAPE,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModePreference {
    System,
    Light,
    Dark,
}

impl ModePreference {
    pub const ALL: [ModePreference; 3] = [
        ModePreference::System,
        ModePreference::Light,
        ModePreference::Dark,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ModePreference::System => "system",
            ModePreference::Light => "light",
            ModePreference::Dark => "dark",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            ModePreference::System => "System",
            ModePreference::Light => "Light",
            ModePreference::Dark => "Dark",
        }
    }
}

#[derive(Clone, Copy)]
struct ActiveState {
    theme: ThemeId,
    mode: ModePreference,
    dark: bool,
}

static ACTIVE: RwLock<ActiveState> = RwLock::new(ActiveState {
    theme: ThemeId::Ticket,
    mode: ModePreference::System,
    dark: false,
});

static PREFS_PATH: OnceLock<PathBuf> = OnceLock::new();

fn active() -> ActiveState {
    *ACTIVE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn palette() -> &'static Palette {
    let state = active();
    if state.dark {
        state.theme.dark()
    } else {
        state.theme.light()
    }
}

fn shape() -> &'static Shape {
    active().theme.shape()
}

fn fonts() -> &'static Fonts {
    active().theme.fonts()
}

pub fn current_theme() -> ThemeId {
    active().theme
}

pub fn current_mode() -> ModePreference {
    active().mode
}

pub fn is_hard_shadow() -> bool {
    shape().hard_shadow
}

pub fn uppercase_headings() -> bool {
    shape().uppercase_headings
}

pub fn is_phantom() -> bool {
    matches!(active().theme, ThemeId::PhantomBold | ThemeId::PhantomCalm)
}

pub fn sans() -> &'static str {
    fonts().sans
}

pub fn display() -> &'static str {
    fonts().display
}

pub fn condensed() -> &'static str {
    fonts().condensed
}

pub fn mono() -> &'static str {
    fonts().mono
}

/// Scales a base radius with the active theme so sharp themes stay square.
pub fn rd(base: f32) -> Pixels {
    px(base * shape().radius_scale)
}

/// Hard offset shadow used by themes with the "bold" chrome treatment.
pub fn shadow(offset: f32) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(offset), px(offset), border().into())]
}

/// Uppercases headings for themes that use display capitals.
pub fn heading_text(text: &str) -> String {
    if uppercase_headings() {
        text.to_uppercase()
    } else {
        text.to_string()
    }
}

// ---------- palette accessors used by the pages and shared widgets ----------

pub fn paper() -> Rgba {
    palette().canvas
}
pub fn paper_2() -> Rgba {
    palette().surface
}
pub fn paper_3() -> Rgba {
    palette().surface_muted
}
pub fn row_alt() -> Rgba {
    palette().surface_alt
}
pub fn ink() -> Rgba {
    palette().ink
}
pub fn ink_2() -> Rgba {
    palette().ink_secondary
}
pub fn muted() -> Rgba {
    palette().ink_muted
}
pub fn border() -> Rgba {
    palette().border
}
pub fn border_muted() -> Rgba {
    palette().border_muted
}
pub fn red() -> Rgba {
    palette().primary
}
pub fn red_2() -> Rgba {
    palette().primary_hover
}
pub fn red_soft() -> Rgba {
    palette().primary_soft
}
pub fn on_primary() -> Rgba {
    palette().on_primary
}
pub fn blue() -> Rgba {
    palette().info
}
pub fn blue_2() -> Rgba {
    palette().info_hover
}
pub fn blue_soft() -> Rgba {
    palette().info_soft
}
pub fn on_info() -> Rgba {
    palette().on_info
}
pub fn yellow() -> Rgba {
    palette().warning
}
pub fn yellow_hover() -> Rgba {
    palette().warning_hover
}
pub fn yellow_soft() -> Rgba {
    palette().warning_soft
}
pub fn on_warning() -> Rgba {
    palette().on_warning
}
pub fn green() -> Rgba {
    palette().success
}
pub fn green_soft() -> Rgba {
    palette().success_soft
}
pub fn danger() -> Rgba {
    palette().danger
}
pub fn overlay() -> Rgba {
    palette().overlay
}

/// Weight for display-font headings; Anton ships a single regular face.
pub fn display_weight() -> FontWeight {
    if is_phantom() {
        FontWeight::NORMAL
    } else {
        FontWeight::BOLD
    }
}

pub const BOLD: FontWeight = FontWeight::BOLD;
pub const SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;
pub const MEDIUM: FontWeight = FontWeight::MEDIUM;

// ---------- theme installation and switching ----------

fn resolve_dark(mode: ModePreference, appearance: WindowAppearance) -> bool {
    match mode {
        ModePreference::Light => false,
        ModePreference::Dark => true,
        ModePreference::System => matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

fn set_active(theme: ThemeId, mode: ModePreference, dark: bool) {
    let mut state = ACTIVE
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *state = ActiveState { theme, mode, dark };
}

fn prefs_path() -> PathBuf {
    PREFS_PATH
        .get()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("appearance.conf"))
}

fn load_prefs() -> (ThemeId, ModePreference) {
    let text = fs::read_to_string(prefs_path()).unwrap_or_default();
    let mut theme = ThemeId::Ticket;
    let mut mode = ModePreference::System;
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "theme" => {
                if let Some(parsed) = ThemeId::from_key(value.trim()) {
                    theme = parsed;
                }
            }
            "mode" => {
                if let Some(parsed) = ModePreference::from_key(value.trim()) {
                    mode = parsed;
                }
            }
            _ => {}
        }
    }
    (theme, mode)
}

fn save_prefs() {
    let Some(path) = PREFS_PATH.get() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let state = active();
    let body = format!("theme={}\nmode={}\n", state.theme.key(), state.mode.key());
    let tmp = path.with_extension("conf.tmp");
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(tmp, path);
    }
}

fn apply_kit_theme(cx: &mut gpui_kit::App) {
    let state = active();
    let p = if state.dark {
        state.theme.dark()
    } else {
        state.theme.light()
    };
    let shape = state.theme.shape();

    Theme::change(
        if state.dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );

    let mut colors = if state.dark {
        *ThemeColor::dark()
    } else {
        *ThemeColor::light()
    };

    colors.background = p.canvas.into();
    colors.foreground = p.ink.into();
    colors.border = p.border.into();
    colors.input = p.border.into();
    colors.ring = p.ring.into();
    colors.selection = p.selection.into();
    colors.overlay = p.overlay.into();

    colors.popover = p.surface.into();
    colors.popover_foreground = p.ink.into();

    colors.muted = p.surface_muted.into();
    colors.muted_foreground = p.ink_muted.into();
    colors.accent = p.surface_muted.into();
    colors.accent_foreground = p.ink.into();

    colors.primary = p.primary.into();
    colors.primary_foreground = p.on_primary.into();
    colors.primary_hover = p.primary_hover.into();
    colors.primary_active = p.primary_hover.into();
    colors.secondary = p.surface_muted.into();
    colors.secondary_foreground = p.ink.into();
    colors.secondary_hover = p.canvas.into();
    colors.secondary_active = p.selection.into();

    colors.danger = p.danger.into();
    colors.danger_foreground = p.on_danger.into();
    colors.danger_hover = p.danger_hover.into();
    colors.danger_active = p.danger_hover.into();
    colors.info = p.info.into();
    colors.info_foreground = p.on_info.into();
    colors.info_hover = p.info_hover.into();
    colors.info_active = p.info_hover.into();
    colors.success = p.success.into();
    colors.success_foreground = p.on_success.into();
    colors.success_hover = p.success_hover.into();
    colors.success_active = p.success_hover.into();
    colors.warning = p.warning.into();
    colors.warning_foreground = p.on_warning.into();
    colors.warning_hover = p.warning_hover.into();
    colors.warning_active = p.warning_hover.into();

    colors.link = p.info.into();
    colors.link_hover = p.info_hover.into();
    colors.link_active = p.info_hover.into();

    colors.button = p.surface.into();
    colors.button_foreground = p.ink.into();
    colors.button_hover = p.row_hover.into();
    colors.button_active = p.row_hover.into();
    colors.button_primary = p.primary.into();
    colors.button_primary_foreground = p.on_primary.into();
    colors.button_primary_hover = p.primary_hover.into();
    colors.button_primary_active = p.primary_hover.into();
    colors.button_secondary = p.ink.into();
    colors.button_secondary_foreground = p.surface.into();
    colors.button_secondary_hover = p.ink_secondary.into();
    colors.button_secondary_active = p.ink_secondary.into();
    colors.button_danger = p.danger.into();
    colors.button_danger_foreground = p.on_danger.into();
    colors.button_danger_hover = p.danger_hover.into();
    colors.button_danger_active = p.danger_hover.into();
    colors.button_info = p.info.into();
    colors.button_info_foreground = p.on_info.into();
    colors.button_info_hover = p.info_hover.into();
    colors.button_info_active = p.info_hover.into();
    colors.button_success = p.success.into();
    colors.button_success_foreground = p.on_success.into();
    colors.button_success_hover = p.success_hover.into();
    colors.button_success_active = p.success_hover.into();
    colors.button_warning = p.warning.into();
    colors.button_warning_foreground = p.on_warning.into();
    colors.button_warning_hover = p.warning_hover.into();
    colors.button_warning_active = p.warning_hover.into();

    colors.group_box = p.surface.into();
    colors.group_box_foreground = p.ink.into();
    colors.switch = p.surface_muted.into();
    colors.switch_thumb = p.surface.into();

    colors.list = p.surface.into();
    colors.list_even = p.canvas.into();
    colors.list_head = p.surface_muted.into();
    colors.list_hover = p.row_hover.into();
    colors.list_active = p.row_hover.into();
    colors.list_active_border = p.ink.into();
    colors.list_highlight_foreground = p.info.into();

    colors.table = p.surface.into();
    colors.table_even = p.canvas.into();
    colors.table_hover = p.row_hover.into();
    colors.table_active = p.selection.into();
    colors.table_active_border = p.ink.into();
    colors.table_row_border = p.border_muted.into();
    colors.table_head = p.table_head.into();
    colors.table_head_foreground = p.table_head_fg.into();
    colors.table_foot = p.surface_muted.into();
    colors.table_foot_foreground = p.ink.into();

    colors.scrollbar = p.surface_muted.into();
    colors.scrollbar_thumb = p.ink_muted.into();
    colors.scrollbar_thumb_hover = p.ink_secondary.into();

    colors.tab = p.surface.into();
    colors.tab_active = p.surface_muted.into();
    colors.tab_active_foreground = p.ink.into();
    colors.tab_foreground = p.ink_secondary.into();
    colors.tab_bar = p.canvas.into();
    colors.tab_bar_segmented = p.surface_muted.into();

    let font_family = state.theme.fonts().sans;
    let mono_family = state.theme.fonts().mono;

    Theme::update(cx, |theme| {
        theme.colors = colors;
        theme.font_family = font_family.into();
        theme.mono_font_family = mono_family.into();
        theme.font_size = px(16.);
        theme.mono_font_size = px(13.);
        theme.radius = px(shape.radius);
        theme.radius_lg = px(shape.radius_lg);
        theme.shadow = false;
        theme.focus_ring = true;
        theme.notification.placement = Anchor::BottomRight;
        theme.notification.margins = Edges {
            top: px(16.),
            right: px(22.),
            bottom: px(22.),
            left: px(16.),
        };
        theme.notification.width = px(430.);
    });
}

/// Loads persisted appearance preferences and installs the active theme.
pub fn install(cx: &mut gpui_kit::App, config_dir: &Path) {
    let _ = PREFS_PATH.set(config_dir.join("appearance.conf"));
    let (theme, mode) = load_prefs();
    let dark = resolve_dark(mode, cx.window_appearance());
    set_active(theme, mode, dark);
    apply_kit_theme(cx);
}

/// Re-resolves a system-mode preference using the given window appearance.
pub fn sync_system_appearance_for(cx: &mut gpui_kit::App, appearance: WindowAppearance) {
    let state = active();
    let dark = resolve_dark(state.mode, appearance);
    if dark != state.dark {
        set_active(state.theme, state.mode, dark);
        apply_kit_theme(cx);
    }
}

pub fn set_theme(cx: &mut gpui_kit::App, theme: ThemeId) {
    let state = active();
    let dark = resolve_dark(state.mode, cx.window_appearance());
    set_active(theme, state.mode, dark);
    save_prefs();
    apply_kit_theme(cx);
}

pub fn set_mode_preference(cx: &mut gpui_kit::App, mode: ModePreference) {
    let state = active();
    let dark = resolve_dark(mode, cx.window_appearance());
    set_active(state.theme, mode, dark);
    save_prefs();
    apply_kit_theme(cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_keys_round_trip() {
        for theme in ThemeId::ALL {
            assert_eq!(ThemeId::from_key(theme.key()), Some(theme));
            assert!(!theme.label().is_empty());
            assert!(!theme.description().is_empty());
        }
        assert_eq!(ThemeId::from_key("unknown"), None);
    }

    #[test]
    fn mode_keys_round_trip() {
        for mode in ModePreference::ALL {
            assert_eq!(ModePreference::from_key(mode.key()), Some(mode));
        }
        assert_eq!(ModePreference::from_key("unknown"), None);
    }

    fn luminance(color: Rgba) -> f32 {
        0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
    }

    #[test]
    fn theme_metadata_matches_generated_catalog() {
        let generated: Vec<&str> = tokens::THEME_METAS.iter().map(|meta| meta.key).collect();
        let order: Vec<&str> = ThemeId::ALL.iter().map(|theme| theme.key()).collect();
        assert_eq!(order, generated);
        for theme in ThemeId::ALL {
            assert_eq!(theme.key(), theme.meta().key);
            assert!(!theme.label().is_empty());
            assert!(!theme.description().is_empty());
            assert_eq!(theme.swatches().len(), 4);
        }
    }

    #[test]
    fn every_theme_has_distinct_light_and_dark_palettes() {
        for theme in ThemeId::ALL {
            let light = theme.light();
            let dark = theme.dark();
            assert!(
                luminance(light.canvas) > luminance(dark.canvas),
                "{} light canvas should be lighter than dark",
                theme.key()
            );
            assert!(
                luminance(light.ink) < luminance(dark.ink),
                "{} light ink should be darker than dark",
                theme.key()
            );
            assert!(!theme.fonts().sans.is_empty());
            assert!(theme.shape().radius >= 0.0);
        }
    }

    #[test]
    fn system_mode_follows_os_appearance() {
        assert!(!resolve_dark(
            ModePreference::System,
            WindowAppearance::Light
        ));
        assert!(resolve_dark(ModePreference::System, WindowAppearance::Dark));
        assert!(resolve_dark(
            ModePreference::System,
            WindowAppearance::VibrantDark
        ));
        assert!(!resolve_dark(ModePreference::Light, WindowAppearance::Dark));
        assert!(resolve_dark(ModePreference::Dark, WindowAppearance::Light));
    }
}
