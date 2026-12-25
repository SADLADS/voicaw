//! Buttons with words on them, as the stylesheet's `.btn` ones, and the ring round what the keyboard's at.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, Hsla, Role, SharedString, Stateful, Window, div,
    prelude::*, px, transparent_black,
};
use voicaw_client::theme::{Colours, RADIUS_MD};

use crate::look::Looks;
use crate::named::Named;
use crate::ui::{TEXT, colour, text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Primary,
    /// Cancel, Back: nothing that wants attention.
    Secondary,
    Danger,
}

struct Shades {
    front: Hsla,
    behind: Hsla,
    line: Hsla,
    behind_under: Hsla,
    behind_pressed: Hsla,
    line_pressed: Hsla,
}

impl Kind {
    fn shades(self, colours: &Colours, is_disabled: bool) -> Shades {
        let (front, behind, line, under, pressed, line_pressed) = match self {
            Self::Primary => (
                colours.on_accent,
                colours.accent,
                colours.accent,
                colours.accent_hover,
                colours.accent_strong,
                colours.accent_strong,
            ),
            Self::Secondary => (
                if is_disabled { colours.fg_muted } else { colours.fg },
                colours.bg_elevated,
                colours.border_light,
                colours.bg_elevated_hover,
                colours.bg_elevated_hover,
                colours.fg_muted,
            ),
            Self::Danger => (
                colours.on_accent,
                colours.danger,
                colours.danger,
                colours.danger_hover,
                colours.danger_hover,
                colours.danger_hover,
            ),
        };
        Shades {
            front: colour(front),
            behind: colour(behind),
            line: colour(line),
            behind_under: colour(under),
            behind_pressed: colour(pressed),
            line_pressed: colour(line_pressed),
        }
    }
}

type Press = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    name: Option<&'static str>,
    kind: Kind,
    is_small: bool,
    is_disabled: bool,
    focus: Option<FocusHandle>,
    press: Option<Press>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            name: None,
            kind: Kind::default(),
            is_small: false,
            is_disabled: false,
            focus: None,
            press: None,
        }
    }

    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// As those of a dialog are.
    pub fn small(mut self) -> Self {
        self.is_small = true;
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    /// One of the caller's, to give it the keyboard. It has its own otherwise.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// For compare/drive.mjs.
    pub fn called(mut self, name: &'static str) -> Self {
        self.name = Some(name);
        self
    }

    /// Also Enter and Space, when the keyboard's at it.
    pub fn on_press(
        mut self,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.press = Some(Rc::new(press));
        self
    }
}

/// A handle that lasts as long as what's drawn under this id.
pub fn own_focus(id: ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window.use_keyed_state(id, cx, |_, cx| cx.focus_handle()).read(cx).clone()
}

/// The ring round `focus`'s element (which has to be `relative`), `radius` its own: only when it was reached
/// with the keyboard. Its line is outside, 2 px away.
pub fn ring(focus: &FocusHandle, radius: f32, window: &Window, cx: &App) -> Option<Div> {
    // The element's own border: where a child's edges are measured from is inside of it.
    const BORDER: f32 = 1.;
    let away = -(4. + BORDER);
    (focus.is_focused(window) && window.last_input_was_keyboard()).then(|| {
        div()
            .absolute()
            .top(px(away))
            .bottom(px(away))
            .left(px(away))
            .right(px(away))
            .rounded(px(radius + 4.))
            .border_2()
            .border_color(colour(cx.colours().accent_text))
    })
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = match self.focus {
            Some(focus) => focus,
            None => own_focus(self.id.clone(), window, cx),
        }
        .tab_stop(!self.is_disabled);
        let shades = self.kind.shades(cx.colours(), self.is_disabled);
        let (across, down, size) = if self.is_small { (8., 4., 14.) } else { (12., 6., TEXT) };
        let button = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .track_focus(&focus)
            .relative()
            .flex_none()
            .px(px(across))
            .py(px(down))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(shades.line)
            .bg(shades.behind)
            .text_color(shades.front)
            .text_size(px(size))
            .font_weight(gpui::FontWeight::MEDIUM)
            .whitespace_nowrap()
            .when(self.is_disabled, |it| it.opacity(0.65))
            .when_some(self.press.filter(|_| !self.is_disabled), |it, press| {
                it.cursor_pointer()
                    .hover(|it| it.bg(shades.behind_under))
                    .active(|it| it.bg(shades.behind_pressed).border_color(shades.line_pressed))
                    .on_click(move |click, window, cx| press(click, window, cx))
            })
            .child(text(self.label))
            .children(ring(&focus, RADIUS_MD, window, cx));
        match self.name {
            Some(name) => button.named(name),
            None => button,
        }
    }
}

/// The × of what can be closed.
pub fn close(
    id: impl Into<ElementId>,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    const RADIUS: f32 = 6.;
    let id = id.into();
    let focus = own_focus(id.clone(), window, cx).tab_stop(true);
    let (front, behind) = (cx.colours().fg, cx.colours().bg_elevated_hover);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(cx.t("common.close"))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS))
        // For the ring, which is measured from inside of a border.
        .border_1()
        .border_color(transparent_black())
        .text_size(px(24.))
        .line_height(px(24.))
        .text_color(colour(cx.colours().fg_muted))
        .hover(|it| it.text_color(colour(front)).bg(colour(behind)))
        .cursor_pointer()
        .on_click(press)
        .child("×")
        .children(ring(&focus, RADIUS, window, cx))
}
