use gpui_kit::component::Sizable as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _, Toggle};
use gpui_kit::component::tag::Tag;
use gpui_kit::{
    App, ClickEvent, Div, FontWeight, IntoElement, ParentElement, Rgba, SharedString, Styled,
    Window, div, prelude::*, px,
};

use crate::ui::theme::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Default,
    Primary,
    Blue,
    Ink,
    Yellow,
    Ghost,
    DangerOutline,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnSize {
    Sm,
    Md,
    Lg,
}

pub fn button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    kind: BtnKind,
    size: BtnSize,
) -> Button {
    let (h, px_size, py_size, text_size) = match size {
        BtnSize::Sm => (28., 9., 3., 12.),
        BtnSize::Md => (36., 12., 6., 14.),
        BtnSize::Lg => (44., 16., 8., 15.),
    };
    let mut button = match kind {
        BtnKind::Default => Button::new(id).label(label),
        BtnKind::Primary => Button::new(id).label(label).primary(),
        BtnKind::Blue => Button::new(id).label(label).info(),
        BtnKind::Ink => Button::new(id).label(label).secondary(),
        BtnKind::Yellow => Button::new(id).label(label).warning(),
        BtnKind::Ghost => Button::new(id).label(label).ghost(),
        BtnKind::DangerOutline => Button::new(id).label(label).danger().outline(),
    };
    button = match size {
        BtnSize::Sm => button.xsmall(),
        BtnSize::Md => button,
        BtnSize::Lg => button.large(),
    };
    button = button
        .h(px(h))
        .px(px(px_size))
        .py(px(py_size))
        .rounded(px(8.))
        .font_family(SANS)
        .font_weight(BOLD)
        .text_size(px(text_size));
    if matches!(
        kind,
        BtnKind::Primary | BtnKind::Blue | BtnKind::Ink | BtnKind::Yellow
    ) {
        button = button.border_1().border_color(ink());
    }
    button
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
        .rounded(px(999.))
        .border_1()
        .border_color(ink())
        .font_family(SANS)
        .font_weight(SEMIBOLD)
        .text_size(px(12.))
        .bg(if active { ink() } else { paper_2() })
        .text_color(if active { paper_2() } else { ink() })
        .on_click(move |_checked, window, cx| {
            on_click(&ClickEvent::default(), window, cx);
        })
}

pub fn badge(label: impl Into<SharedString>, bg: Rgba, fg: Rgba) -> Tag {
    Tag::custom(bg.into(), fg.into(), ink().into())
        .rounded(px(999.))
        .px(px(8.))
        .py(px(2.))
        .font_family(MONO)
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

pub fn ticket() -> Div {
    div()
        .flex()
        .flex_col()
        .bg(paper_2())
        .border_1()
        .border_color(ink())
        .rounded(px(12.))
}

pub fn page_heading(eyebrow: &str, title: &str, subtitle: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .font_family(MONO)
                .text_size(px(12.))
                .text_color(red())
                .child(eyebrow.to_string().to_uppercase()),
        )
        .child(
            div()
                .font_family(SANS)
                .font_weight(BOLD)
                .text_size(px(34.))
                .text_color(ink())
                .child(title.to_string()),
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
                .font_family(MONO)
                .text_size(px(11.))
                .text_color(ink_2())
                .child(label.to_string().to_uppercase()),
        )
        .child(child)
}

pub fn field_input(label: &str, input: &gpui_kit::Entity<crate::ui::input::TextInput>) -> Div {
    field(label, crate::ui::input::input_view(input))
}

pub fn label(text: &str) -> Div {
    div()
        .font_family(MONO)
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
                .font_family(SANS)
                .font_weight(BOLD)
                .text_size(px(21.))
                .text_color(ink())
                .child(title.to_string()),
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
        .border_color(ink())
        .rounded(px(10.))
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
                        .font_family(MONO)
                        .text_size(px(11.))
                        .text_color(ink_2())
                        .child(label_text.to_string().to_uppercase()),
                )
                .child(
                    div()
                        .font_family(SANS)
                        .font_weight(BOLD)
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

pub fn banner(kind: &str, title: &str, message: Option<&str>) -> Alert {
    let (bg, alert) = match kind {
        "error" => (
            red_soft(),
            Alert::error(
                format!("banner-error-{title}"),
                message.unwrap_or("").to_string(),
            ),
        ),
        "success" => (
            green_soft(),
            Alert::success(
                format!("banner-success-{title}"),
                message.unwrap_or("").to_string(),
            ),
        ),
        "warning" => (
            yellow_soft(),
            Alert::warning(
                format!("banner-warning-{title}"),
                message.unwrap_or("").to_string(),
            ),
        ),
        _ => (
            blue_soft(),
            Alert::info(
                format!("banner-info-{title}"),
                message.unwrap_or("").to_string(),
            ),
        ),
    };
    alert
        .title(title.to_string())
        .bg(bg)
        .text_color(ink())
        .border_1()
        .border_color(ink())
        .rounded(px(9.))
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
        .border_color(ink())
        .rounded(px(10.))
        .child(
            div()
                .text_size(px(26.))
                .text_color(ink_2())
                .child(mark.to_string()),
        )
        .child(
            div()
                .font_family(SANS)
                .font_weight(BOLD)
                .text_size(px(18.))
                .text_color(ink())
                .child(title.to_string()),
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
        .font_family(SANS)
        .font_weight(BOLD)
        .text_size(px(size))
        .text_color(color)
        .child(text.into())
}

pub fn mono_text(text: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    div()
        .font_family(MONO)
        .font_weight(FontWeight::NORMAL)
        .text_size(px(size))
        .text_color(color)
        .child(text.into())
}
