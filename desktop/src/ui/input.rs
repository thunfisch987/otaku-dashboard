//! GPUI Kit input wrapper used throughout the app.
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window, prelude::*};

use crate::app::AppRoot;

pub type TextInput = InputState;

pub fn new_input(
    cx: &mut Context<AppRoot>,
    window: &mut Window,
    placeholder: &str,
    initial: &str,
) -> Entity<TextInput> {
    let placeholder = placeholder.to_string();
    let initial = initial.to_string();
    cx.new(|cx| {
        let state = TextInput::new(window, cx).placeholder(placeholder);
        if initial.is_empty() {
            state
        } else {
            state.default_value(initial)
        }
    })
}

/// Observes text changes and focus/blur so the root view re-renders.
pub fn subscribe_input(cx: &mut Context<AppRoot>, input: &Entity<TextInput>) -> Subscription {
    cx.subscribe(input, |_, _, event: &InputEvent, cx| {
        if matches!(
            event,
            InputEvent::Change | InputEvent::Focus | InputEvent::Blur
        ) {
            cx.notify();
        }
    })
}

pub fn input_view(input: &Entity<TextInput>) -> Input {
    Input::new(input).w_full()
}
