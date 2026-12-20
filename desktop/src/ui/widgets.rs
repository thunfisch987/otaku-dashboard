use gpui_kit::{
    Div, FontWeight, IntoElement, ParentElement, Rgba, SharedString, Stateful, Styled, div,
    prelude::*, px, rgb,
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
) -> Stateful<Div> {
    let (bg, fg, border, hover_bg) = match kind {
        BtnKind::Default => (paper_2(), ink(), ink(), yellow_soft()),
        BtnKind::Primary => (red(), rgb(0xffffff), ink(), red_2()),
        BtnKind::Blue => (blue(), rgb(0xffffff), ink(), blue_2()),
        BtnKind::Ink => (ink(), paper_2(), ink(), ink_2()),
        BtnKind::Yellow => (yellow(), ink(), ink(), rgb(0xffc85a)),
        BtnKind::Ghost => (
            paper_2().opacity(0.0),
            ink(),
            paper_2().opacity(0.0),
            paper_3(),
        ),
        BtnKind::DangerOutline => (paper_2(), red_2(), red_2(), red_soft()),
    };
    let (h, px_size, py_size, text_size) = match size {
        BtnSize::Sm => (px(28.), px(9.), px(3.), px(12.)),
        BtnSize::Md => (px(36.), px(12.), px(6.), px(14.)),
        BtnSize::Lg => (px(44.), px(16.), px(8.), px(15.)),
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_1()
        .h(h)
        .px(px_size)
        .py(py_size)
        .bg(bg)
        .text_color(fg)
        .border_1()
        .border_color(border)
        .rounded(px(8.))
        .text_size(text_size)
        .font_family(SANS)
        .font_weight(BOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(label.into())
}

pub fn badge(label: impl Into<SharedString>, bg: Rgba, fg: Rgba) -> Div {
    div()
        .flex_none()
        .px(px(8.))
        .py(px(2.))
        .bg(bg)
        .text_color(fg)
        .border_1()
        .border_color(ink())
        .rounded(px(999.))
        .font_family(MONO)
        .text_size(px(11.))
        .font_weight(MEDIUM)
        .child(label.into())
}

pub fn status_badge(label: &str, class: &str) -> Div {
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
        .border_color(ink())
        .rounded(px(9.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(22.))
                .rounded(px(999.))
                .bg(ink())
                .text_color(paper_2())
                .font_family(MONO)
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
                        .font_family(SANS)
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
