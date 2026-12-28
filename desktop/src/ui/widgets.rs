use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _, Toggle};
use gpui_kit::component::tag::Tag;
use gpui_kit::{
    App, ClickEvent, Div, FontWeight, IntoElement, ParentElement, Rgba, SharedString, Styled,
    Window, div, prelude::*, px,
};

use crate::ui::theme::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Default,
    Ink,
    Ghost,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnSize {
    Sm,
    Md,
    Lg,
}

fn style_button(button: Button, size: BtnSize) -> Button {
    let (h, px_size, py_size, text_size) = match size {
        BtnSize::Sm => (28., 9., 3., 12.),
        BtnSize::Md => (36., 12., 6., 14.),
        BtnSize::Lg => (44., 16., 8., 15.),
    };
    let button = match size {
        BtnSize::Sm => button.xsmall(),
        BtnSize::Md => button,
        BtnSize::Lg => button.large(),
    };
    let button = button
        .h(px(h))
        .px(px(px_size))
        .py(px(py_size))
        .rounded(rd(8.))
        .font_family(if is_phantom() { condensed() } else { sans() })
        .font_weight(BOLD)
        .text_size(px(text_size))
        .cursor_pointer();
    if is_hard_shadow() {
        button.shadow(shadow(3.))
    } else {
        button
    }
}

struct LedgerButtonColors {
    border: Rgba,
    bg: Rgba,
    fg: Rgba,
    hover_bg: Rgba,
    hover_fg: Rgba,
}

fn custom_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    size: BtnSize,
    cx: &gpui_kit::App,
    colors: LedgerButtonColors,
) -> Button {
    let button = Button::new(id).label(label).custom(
        ButtonCustomVariant::new(cx)
            .color(colors.border.into())
            .foreground(colors.hover_fg.into())
            .hover_foreground(colors.hover_fg.into())
            .hover(colors.hover_bg.into())
            .active(colors.hover_bg.into()),
    );
    style_button(button, size)
        .bg(colors.bg)
        .text_color(colors.fg)
        .border_1()
        .border_color(colors.border)
}

pub fn button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    kind: BtnKind,
    size: BtnSize,
) -> Button {
    let mut button = match kind {
        BtnKind::Default => Button::new(id).label(label),
        BtnKind::Ink => Button::new(id).label(label).secondary(),
        BtnKind::Ghost => Button::new(id).label(label).ghost(),
    };
    button = style_button(button, size);
    if matches!(kind, BtnKind::Ink) {
        button = button.border_1().border_color(border());
    }
    button
}

pub fn primary_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    size: BtnSize,
    cx: &gpui_kit::App,
) -> Button {
    custom_button(
        id,
        label,
        size,
        cx,
        LedgerButtonColors {
            border: border(),
            bg: red(),
            fg: on_primary(),
            hover_bg: red_2(),
            hover_fg: on_primary(),
        },
    )
}

pub fn blue_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    size: BtnSize,
    cx: &gpui_kit::App,
) -> Button {
    custom_button(
        id,
        label,
        size,
        cx,
        LedgerButtonColors {
            border: border(),
            bg: blue(),
            fg: on_info(),
            hover_bg: blue_2(),
            hover_fg: on_info(),
        },
    )
}

pub fn yellow_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    size: BtnSize,
    cx: &gpui_kit::App,
) -> Button {
    custom_button(
        id,
        label,
        size,
        cx,
        LedgerButtonColors {
            border: border(),
            bg: yellow(),
            fg: on_warning(),
            hover_bg: yellow_hover(),
            hover_fg: on_warning(),
        },
    )
}

/// Solid ledger danger outline: paper fill, solid red border and text, soft red
/// hover with ink text for AA contrast.
pub fn danger_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    size: BtnSize,
    cx: &gpui_kit::App,
) -> Button {
    custom_button(
        id,
        label,
        size,
        cx,
        LedgerButtonColors {
            border: danger(),
            bg: paper_2(),
            fg: danger(),
            hover_bg: red_soft(),
            hover_fg: ink(),
        },
    )
}

/// Pill toggle used for mutually exclusive filters and category chips.
pub fn filter_chip(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Toggle {
    Toggle::new(id)
        .label(label)
        .checked(active)
        .h(px(28.))
        .px(px(10.))
        .py(px(0.))
        .rounded(rd(999.))
        .border_1()
        .border_color(border())
        .font_family(sans())
        .font_weight(SEMIBOLD)
        .text_size(px(12.))
        .bg(if active { ink() } else { paper_2() })
        .text_color(if active { paper_2() } else { ink() })
        .cursor_pointer()
        .on_click(move |_checked, window, cx| {
            on_click(&ClickEvent::default(), window, cx);
        })
}

pub fn badge(label: impl Into<SharedString>, bg: Rgba, fg: Rgba) -> Tag {
    Tag::custom(bg.into(), fg.into(), border().into())
        .flex_none()
        .rounded(rd(999.))
        .px(px(8.))
        .py(px(2.))
        .font_family(mono())
        .text_size(px(11.))
        .font_weight(MEDIUM)
        .child(label.into())
}

pub fn status_badge(label: &str, class: &str) -> Tag {
    let (bg, fg) = match class {
        "open" => (green_soft(), ink()),
        "closed" => (yellow_soft(), ink()),
        "inactive" => (paper_3(), ink_2()),
        _ => (paper_2(), ink()),
    };
    badge(label.to_string(), bg, fg)
}

/// Full-area modal backdrop with a centered card. The gutter keeps the card
/// clear of the window edges; cards cap their own height with `max_h_full()`.
pub fn modal_overlay(card: impl IntoElement) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .bg(overlay())
        .occlude()
        .child(card)
}

pub fn ticket() -> Div {
    let ticket = div()
        .flex()
        .flex_col()
        .bg(paper_2())
        .border_1()
        .border_color(border())
        .rounded(rd(12.));
    if is_hard_shadow() {
        ticket.shadow(shadow(4.))
    } else {
        ticket
    }
}

pub fn page_heading(eyebrow: &str, title: &str, subtitle: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .font_family(mono())
                .text_size(px(12.))
                .text_color(red())
                .child(eyebrow.to_string().to_uppercase()),
        )
        .child(
            div()
                .font_family(display())
                .font_weight(display_weight())
                .text_size(px(34.))
                .text_color(ink())
                .child(heading_text(title)),
        )
        .child(
            div()
                .max_w(px(720.))
                .text_size(px(15.))
                .text_color(ink_2())
                .child(subtitle.to_string()),
        )
}

pub fn field(label: &str, child: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w(px(0.))
        .child(
            div()
                .font_family(mono())
                .text_size(px(11.))
                .text_color(ink_2())
                .child(label.to_string().to_uppercase()),
        )
        .child(child)
}

pub fn field_input_locked(
    label: &str,
    input: &gpui_kit::Entity<crate::ui::input::TextInput>,
    disabled: bool,
) -> Div {
    field(
        label,
        crate::ui::input::input_view(input).disabled(disabled),
    )
}

pub fn label(text: &str) -> Div {
    div()
        .font_family(mono())
        .text_size(px(11.))
        .text_color(ink_2())
        .child(text.to_string().to_uppercase())
}

pub fn section_title(title: &str, subtitle: Option<&str>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .font_family(display())
                .font_weight(display_weight())
                .text_size(px(21.))
                .text_color(ink())
                .child(heading_text(title)),
        )
        .when_some(subtitle, |d, sub| {
            d.child(
                div()
                    .text_size(px(13.))
                    .text_color(muted())
                    .child(sub.to_string()),
            )
        })
}

pub fn stat_card(label_text: &str, value: &str, note: &str, accent: Rgba) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(180.))
        .bg(paper_2())
        .border_1()
        .border_color(border())
        .rounded(rd(10.))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .px(px(16.))
                .py(px(12.))
                .border_l(px(6.))
                .border_color(accent)
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(11.))
                        .text_color(ink_2())
                        .child(label_text.to_string().to_uppercase()),
                )
                .child(
                    div()
                        .font_family(display())
                        .font_weight(display_weight())
                        .text_size(px(30.))
                        .text_color(ink())
                        .child(value.to_string()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(muted())
                        .child(note.to_string()),
                ),
        )
}

pub fn banner(kind: &str, title: &str, message: Option<&str>) -> Div {
    let (bg, mark) = match kind {
        "error" => (red_soft(), "!"),
        "success" => (green_soft(), "✓"),
        "warning" => (yellow_soft(), "▲"),
        _ => (blue_soft(), "i"),
    };
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(10.))
        .w_full()
        .px(px(12.))
        .py(px(9.))
        .bg(bg)
        .border_1()
        .border_color(border())
        .rounded(rd(9.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(22.))
                .rounded(rd(999.))
                .bg(ink())
                .text_color(paper_2())
                .font_family(mono())
                .text_size(px(12.))
                .child(mark),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .font_family(sans())
                        .font_weight(BOLD)
                        .text_size(px(14.))
                        .text_color(ink())
                        .child(title.to_string()),
                )
                .when_some(message, |d, msg| {
                    d.child(
                        div()
                            .text_size(px(13.))
                            .text_color(ink_2())
                            .child(msg.to_string()),
                    )
                }),
        )
}

pub fn empty_state(mark: &str, title: &str, message: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .w_full()
        .px(px(24.))
        .py(px(34.))
        .bg(paper_2().opacity(0.6))
        .border_1()
        .border_color(border())
        .rounded(rd(10.))
        .child(
            div()
                .text_size(px(26.))
                .text_color(ink_2())
                .child(mark.to_string()),
        )
        .child(
            div()
                .font_family(display())
                .font_weight(display_weight())
                .text_size(px(18.))
                .text_color(ink())
                .child(heading_text(title)),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(muted())
                .child(message.to_string()),
        )
}

pub fn bold_text(text: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    div()
        .font_family(sans())
        .font_weight(BOLD)
        .text_size(px(size))
        .text_color(color)
        .child(text.into())
}

pub fn mono_text(text: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    div()
        .font_family(mono())
        .font_weight(FontWeight::NORMAL)
        .text_size(px(size))
        .text_color(color)
        .child(text.into())
}
