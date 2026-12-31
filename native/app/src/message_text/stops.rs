//! What Tab comes to in a message's lines: links, spoilers and channels, each with a ring when it's there.

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    AccessibleAction, Context, Div, FocusHandle, KeyDownEvent, MouseButton, Role, SharedString,
    Window, div, prelude::*,
};

use super::words::{Target, Words};
use super::{MessageText, Path};
use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::rich_text::Over;
use crate::selecting::Selection;
use crate::ui::placed;

fn is_same(one: &Target, other: &Target) -> bool {
    match (one, other) {
        (Target::Link(one), Target::Link(other)) => Arc::ptr_eq(one, other),
        _ => one == other,
    }
}

impl MessageText {
    /// Over what can be pressed in the line `number`. One that goes on over several pieces or lines is one stop, at
    /// its start.
    pub(super) fn stops(
        &self,
        number: usize,
        words: &Words,
        path: &mut Path<'_>,
        cx: &mut Context<Self>,
    ) -> Vec<(Range<usize>, Over)> {
        let mut stops: Vec<(Range<usize>, Target)> = Vec::new();
        for (range, target) in &words.targets {
            if matches!(target, Target::Hint(_) | Target::Person(_)) {
                continue;
            }
            match stops.last_mut() {
                Some((last, of)) if last.end == range.start && is_same(of, target) => {
                    last.end = range.end;
                }
                _ => stops.push((range.clone(), target.clone())),
            }
        }
        let before = path.goes_on.take();
        let length = words.paragraph.text().len();
        path.goes_on =
            stops.last().filter(|(range, _)| range.end == length).map(|(_, target)| target.clone());
        let is_rest = |(range, target): &(Range<usize>, Target)| {
            range.start == 0 && before.as_ref().is_some_and(|before| is_same(before, target))
        };
        let line = path.lines_of.get(number);
        let stops = stops.into_iter().filter(|stop| !is_rest(stop)).enumerate();
        let stops = stops.map(|(index, (range, target))| {
            let id = SharedString::from(format!("stop-{number}-{index}"));
            let (role, label) = match &target {
                Target::Spoiler(_) => (Role::Button, cx.t("chat.message.spoiler")),
                Target::Author
                | Target::Versions
                | Target::Answered(_)
                | Target::Pins
                | Target::Threads => {
                    let text = line.map(|line| line.spoken(range.clone(), ""));
                    (Role::Button, text.unwrap_or_default().into())
                }
                _ => {
                    let text = line.map(|line| line.spoken(range.clone(), ""));
                    (Role::Link, text.unwrap_or_default().into())
                }
            };
            let (this, selection) =
                (cx.weak_entity(), self.selecting.as_ref().map(|(it, _)| it.clone()));
            let author = (target == Target::Author).then(|| self.author.clone());
            let over: Over = Box::new(move |piece, window, cx| {
                let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
                if piece > 0 {
                    return div()
                        .relative()
                        .size_full()
                        .children(around(&focus, window, cx))
                        .into_any_element();
                }
                let (pressed, asked) = (target.clone(), target.clone());
                let (with_key, with_reader) = (this.clone(), this.clone());
                let selection = selection.clone();
                div()
                    .id(id.clone())
                    .track_focus(&focus)
                    .role(role)
                    .aria_label(label.clone())
                    .relative()
                    .size_full()
                    .children(author.as_ref().map(placed))
                    .when(author.is_some(), |it| it.named_as(|| format!("author {label}")))
                    // Before it takes the keyboard for itself: selecting can start on it.
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        if let Some(selection) = &selection {
                            Selection::pressed(selection, event, window, cx);
                        }
                    })
                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                        let held = event.keystroke.modifiers;
                        let is_it = match event.keystroke.key.as_str() {
                            "enter" => true,
                            "space" => matches!(
                                pressed,
                                Target::Spoiler(_)
                                    | Target::Answered(_)
                                    | Target::Pins
                                    | Target::Threads
                            ),
                            _ => false,
                        };
                        if is_it && !held.alt && !held.platform {
                            cx.stop_propagation();
                            let is_outside = held.control || held.shift;
                            // It's there as long as it's drawn.
                            let _ = with_key.update(cx, |this, cx| {
                                this.press(pressed.clone(), is_outside, cx);
                            });
                        }
                    })
                    .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                        let _ =
                            with_reader.update(cx, |this, cx| this.press(asked.clone(), false, cx));
                    })
                    .children(around(&focus, window, cx))
                    .into_any_element()
            });
            (range, over)
        });
        stops.collect()
    }
}

fn around(focus: &FocusHandle, window: &Window, cx: &gpui::App) -> Option<Div> {
    ring(focus, 0., 0., window, cx)
}
