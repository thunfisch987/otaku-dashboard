use gpui_kit::component::{Edges, Theme, ThemeColor};
use gpui_kit::{Anchor, FontWeight, Rgba, px, rgb};

pub const SANS: &str = "Bricolage Grotesque";
pub const MONO: &str = "DM Mono";

pub fn paper() -> Rgba {
    rgb(0xf2e8d5)
}
pub fn paper_2() -> Rgba {
    rgb(0xfbf5e8)
}
pub fn paper_3() -> Rgba {
    rgb(0xe7d9be)
}
pub fn row_alt() -> Rgba {
    rgb(0xf7f0e2)
}
pub fn ink() -> Rgba {
    rgb(0x19140f)
}
pub fn ink_2() -> Rgba {
    rgb(0x3b3128)
}
pub fn muted() -> Rgba {
    rgb(0x6f6255)
}
pub fn red() -> Rgba {
    rgb(0xde3a22)
}
pub fn red_2() -> Rgba {
    rgb(0xb72a17)
}
pub fn red_soft() -> Rgba {
    rgb(0xf7c9bd)
}
pub fn blue() -> Rgba {
    rgb(0x3d39ec)
}
pub fn blue_2() -> Rgba {
    rgb(0x2622b5)
}
pub fn blue_soft() -> Rgba {
    rgb(0xcdd0fb)
}
pub fn yellow() -> Rgba {
    rgb(0xf0b33c)
}
pub fn yellow_hover() -> Rgba {
    rgb(0xffc85a)
}
pub fn yellow_soft() -> Rgba {
    rgb(0xf9e2a8)
}
pub fn green() -> Rgba {
    rgb(0x1d7a58)
}
pub fn green_soft() -> Rgba {
    rgb(0xc4e4d2)
}
pub fn overlay() -> Rgba {
    rgb(0x19140f).opacity(0.62)
}
pub fn white() -> Rgba {
    rgb(0xffffff)
}

pub const BOLD: FontWeight = FontWeight::BOLD;
pub const SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;
pub const MEDIUM: FontWeight = FontWeight::MEDIUM;

/// Aligns GPUI Kit's semantic and component palette with the ledger theme.
///
/// Custom ledger widgets keep using the palette functions above; GPUI Kit
/// controls (buttons, tags, alerts, inputs, checkboxes, notifications, …)
/// read these mapped tokens instead of falling back to Kit's default blue-grey
/// palette.
pub fn install(cx: &mut gpui_kit::App) {
    let mut colors = *ThemeColor::light();

    colors.background = paper().into();
    colors.foreground = ink().into();
    colors.border = ink().into();
    colors.input = ink().into();
    colors.ring = blue().into();
    colors.selection = blue_soft().into();
    colors.overlay = overlay().into();

    colors.popover = paper_2().into();
    colors.popover_foreground = ink().into();

    colors.muted = paper_3().into();
    colors.muted_foreground = muted().into();
    colors.accent = paper_3().into();
    colors.accent_foreground = ink().into();

    colors.primary = red().into();
    colors.primary_foreground = white().into();
    colors.primary_hover = red_2().into();
    colors.primary_active = red_2().into();
    colors.secondary = paper_3().into();
    colors.secondary_foreground = ink().into();
    colors.secondary_hover = paper().into();
    colors.secondary_active = yellow_soft().into();

    colors.danger = red_2().into();
    colors.danger_foreground = white().into();
    colors.danger_hover = red().into();
    colors.danger_active = red().into();
    colors.info = blue().into();
    colors.info_foreground = white().into();
    colors.info_hover = blue_2().into();
    colors.info_active = blue_2().into();
    colors.success = green().into();
    colors.success_foreground = white().into();
    colors.success_hover = green().into();
    colors.success_active = green().into();
    colors.warning = yellow().into();
    colors.warning_foreground = ink().into();
    colors.warning_hover = yellow_hover().into();
    colors.warning_active = yellow_hover().into();

    colors.link = blue().into();
    colors.link_hover = blue_2().into();
    colors.link_active = blue_2().into();

    // Button variants mirror the ledger button kinds.
    colors.button = paper_2().into();
    colors.button_foreground = ink().into();
    colors.button_hover = yellow_soft().into();
    colors.button_active = yellow_soft().into();
    colors.button_primary = red().into();
    colors.button_primary_foreground = white().into();
    colors.button_primary_hover = red_2().into();
    colors.button_primary_active = red_2().into();
    colors.button_secondary = ink().into();
    colors.button_secondary_foreground = paper_2().into();
    colors.button_secondary_hover = ink_2().into();
    colors.button_secondary_active = ink_2().into();
    colors.button_danger = red_2().into();
    colors.button_danger_foreground = white().into();
    colors.button_danger_hover = red().into();
    colors.button_danger_active = red().into();
    colors.button_info = blue().into();
    colors.button_info_foreground = white().into();
    colors.button_info_hover = blue_2().into();
    colors.button_info_active = blue_2().into();
    colors.button_success = green().into();
    colors.button_success_foreground = white().into();
    colors.button_success_hover = green().into();
    colors.button_success_active = green().into();
    colors.button_warning = yellow().into();
    colors.button_warning_foreground = ink().into();
    colors.button_warning_hover = yellow_hover().into();
    colors.button_warning_active = yellow_hover().into();

    colors.group_box = paper_2().into();
    colors.group_box_foreground = ink().into();
    colors.switch = paper_3().into();
    colors.switch_thumb = paper_2().into();

    colors.list = paper_2().into();
    colors.list_even = paper().into();
    colors.list_head = paper_3().into();
    colors.list_hover = yellow_soft().into();
    colors.list_active = yellow_soft().into();
    colors.list_active_border = ink().into();
    colors.list_highlight_foreground = blue().into();

    colors.table = paper_2().into();
    colors.table_even = paper().into();
    colors.table_hover = yellow_soft().into();
    colors.table_active = blue_soft().into();
    colors.table_active_border = ink().into();
    colors.table_row_border = ink().opacity(0.18).into();
    colors.table_head = ink().into();
    colors.table_head_foreground = paper_2().into();
    colors.table_foot = paper_3().into();
    colors.table_foot_foreground = ink().into();

    colors.scrollbar = paper_3().into();
    colors.scrollbar_thumb = muted().into();
    colors.scrollbar_thumb_hover = ink_2().into();

    colors.tab = paper_2().into();
    colors.tab_active = paper_3().into();
    colors.tab_active_foreground = ink().into();
    colors.tab_foreground = ink_2().into();
    colors.tab_bar = paper().into();
    colors.tab_bar_segmented = paper_3().into();

    Theme::update(cx, |theme| {
        theme.colors = colors;
        theme.font_family = SANS.into();
        theme.mono_font_family = MONO.into();
        theme.font_size = px(16.);
        theme.mono_font_size = px(13.);
        theme.radius = px(8.);
        theme.radius_lg = px(12.);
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
