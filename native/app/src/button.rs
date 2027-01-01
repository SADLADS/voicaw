//! Buttons with words on them, as the stylesheet's `.btn` ones, and the ring round what the keyboard's at.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, Hsla, Role, SharedString, Stateful, Window, div,
    prelude::*, px, rgb, transparent_black,
};
use voicaw_client::theme::{Colours, RADIUS_MD, TEXT_MD, TEXT_SM, Theme};

use crate::assets::icon as icon_of;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{TEXT, colour, icon, text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Primary,
    /// Cancel, Back: nothing that wants attention.
    Secondary,
    /// The same, with nothing behind it until the pointer's on it.
    Outline,
    Danger,
    /// The same, but less of it: a line round its words.
    DangerLine,
    /// Something's right.
    Success,
    /// What's better thought about first.
    Warning,
    /// Only its words, until the pointer's on it.
    Quiet,
    /// On something that lies over the page.
    Raised,
    /// As a link in a text.
    Link,
    /// Under or beside a form: less than a button, and underlined.
    Underlined,
    /// To a page on the web.
    UnderlinedLink,
    /// The same as a button, in a blue of its own (`.btn-link`).
    BlueLink,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    #[default]
    Normal,
    /// In a pane that couldn't load.
    Middle,
    /// In a dialog.
    Small,
    /// In a line on top of a page.
    Line,
    /// In a notice over everything.
    Notice,
    /// In a toast.
    Little,
    /// No bigger than its words, which are as those around it.
    Bare,
}

struct Shades {
    front: Hsla,
    behind: Hsla,
    line: Hsla,
    line_under: Hsla,
    behind_under: Hsla,
    behind_pressed: Hsla,
    line_pressed: Hsla,
    front_under: Hsla,
}

impl Kind {
    fn is_underlined(self) -> bool {
        matches!(self, Self::Underlined | Self::UnderlinedLink | Self::BlueLink)
    }

    fn shades(self, colours: &Colours, is_disabled: bool) -> Shades {
        let none = transparent_black();
        let full = |front, behind, under, pressed| Shades {
            front: colour(front),
            behind: colour(behind),
            line: colour(behind),
            line_under: colour(behind),
            behind_under: colour(under),
            behind_pressed: colour(pressed),
            line_pressed: colour(pressed),
            front_under: colour(front),
        };
        let bare = |front, under: Hsla, front_under| Shades {
            front: colour(front),
            behind: none,
            line: none,
            line_under: none,
            behind_under: under,
            behind_pressed: under,
            line_pressed: none,
            front_under: colour(front_under),
        };
        let raised = |front| {
            full(front, colours.bg_elevated, colours.bg_elevated_hover, colours.bg_elevated_hover)
        };
        match self {
            Self::Primary => {
                full(colours.on_accent, colours.accent, colours.accent_hover, colours.accent_strong)
            }
            Self::Danger => {
                full(colours.on_accent, colours.danger, colours.danger_hover, colours.danger_hover)
            }
            Self::Success => {
                let under = colours.success_hover;
                full(colours.on_accent, colours.success, under, under)
            }
            Self::DangerLine => Shades {
                front: colour(colours.danger_text),
                behind: none,
                line: colour(colours.danger_text),
                line_under: colour(colours.danger),
                ..full(colours.on_accent, colours.danger, colours.danger, colours.danger_hover)
            },
            Self::Warning => {
                let under = colours.warning_hover;
                full(colours.on_warning, colours.warning, under, under)
            }
            Self::Secondary => Shades {
                line: colour(colours.border_light),
                line_under: colour(colours.border_light),
                line_pressed: colour(colours.fg_muted),
                ..raised(if is_disabled { colours.fg_muted } else { colours.fg })
            },
            Self::Outline => {
                Shades { behind: none, ..Self::Secondary.shades(colours, is_disabled) }
            }
            Self::Raised => raised(colours.fg),
            Self::Quiet => bare(colours.fg_muted, colour(colours.bg_hover), colours.fg),
            Self::Link | Self::UnderlinedLink | Self::BlueLink => {
                bare(colours.link, none, colours.link)
            }
            Self::Underlined => bare(colours.fg_muted, none, colours.fg),
        }
    }
}

const BORDER: f32 = 1.;

type Press = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    name: Option<&'static str>,
    kind: Kind,
    size: Size,
    icon: Option<&'static str>,
    icon_after: Option<&'static str>,
    is_disabled: bool,
    is_tall: bool,
    is_wide: bool,
    least: Option<f32>,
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
            size: Size::default(),
            icon: None,
            icon_after: None,
            is_disabled: false,
            is_tall: false,
            is_wide: false,
            least: None,
            focus: None,
            press: None,
        }
    }

    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Before its words.
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn icon_after(mut self, icon: &'static str) -> Self {
        self.icon_after = Some(icon);
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    /// As high as the fields of a form.
    pub fn tall(mut self) -> Self {
        self.is_tall = true;
        self
    }

    /// As wide as where it is.
    pub fn filling(mut self) -> Self {
        self.is_wide = true;
        self
    }

    /// As wide as the form, too.
    pub fn wide(mut self) -> Self {
        self.is_wide = true;
        self.tall()
    }

    /// However short its words are.
    pub fn at_least(mut self, width: f32) -> Self {
        self.least = Some(width);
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
/// with the keyboard. Its line is outside, 2 px away. `border`: the element's own, as a child's edges are
/// measured from inside of it.
pub fn ring(
    focus: &FocusHandle,
    radius: f32,
    border: f32,
    window: &Window,
    cx: &App,
) -> Option<Div> {
    let away = -(4. + border);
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
        let mut shades = self.kind.shades(cx.colours(), self.is_disabled);
        if self.kind == Kind::BlueLink {
            // Bootstrap's own, by whether the theme is a light one.
            let (front, under) = match cx.theme() {
                Theme::Light | Theme::Slack => (0x0d_6efd, 0x0a_58ca),
                _ => (0x6e_a8fe, 0x8b_b9fe),
            };
            (shades.front, shades.front_under) = (rgb(front).into(), rgb(under).into());
        }
        use gpui::FontWeight;
        // The border's part of it.
        let (across, down, size, weight) = match self.size {
            Size::Normal => (13., 7., Some(TEXT), Some(FontWeight::MEDIUM)),
            Size::Middle => (14., 7., Some(TEXT_MD), Some(FontWeight::MEDIUM)),
            Size::Small => (9., 5., Some(TEXT_MD), Some(FontWeight::MEDIUM)),
            Size::Line => (14., 5., Some(TEXT_MD), Some(FontWeight::MEDIUM)),
            Size::Notice => (14., 7., Some(TEXT_MD), Some(FontWeight::SEMIBOLD)),
            Size::Little => (10., 5., Some(TEXT_SM), Some(FontWeight::SEMIBOLD)),
            Size::Bare => (0., 0., None, None),
        };
        // As high as it's to be, however wide it is.
        let sign = |path| {
            let side = size.unwrap_or(TEXT) * icon_of::wide(path);
            icon(path).size(px(side)).text_color(shades.front)
        };
        let border = if self.size == Size::Bare { 0. } else { BORDER };
        let button = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .track_focus(&focus)
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .when(self.is_tall, |it| it.min_h(px(42.)))
            .when(self.is_wide, |it| it.w_full().justify_center())
            .when_some(self.least, |it, least| it.min_w(px(least)).justify_center())
            .gap(px(6.))
            .px(px(across - border))
            .py(px(down - border))
            .rounded(px(RADIUS_MD))
            .border(px(border))
            .border_color(shades.line)
            .bg(shades.behind)
            .text_color(shades.front)
            .when_some(size, |it, size| it.text_size(px(size)))
            .when_some(weight, |it, weight| it.font_weight(weight))
            .whitespace_nowrap()
            .when(self.kind.is_underlined(), |it| it.underline())
            .when(self.is_disabled, |it| it.opacity(0.65))
            .when_some(self.press.filter(|_| !self.is_disabled), |it, press| {
                it.cursor_pointer()
                    .hover(|it| {
                        let it = it.bg(shades.behind_under).text_color(shades.front_under);
                        it.border_color(shades.line_under)
                    })
                    .active(|it| it.bg(shades.behind_pressed).border_color(shades.line_pressed))
                    .on_click(move |click, window, cx| press(click, window, cx))
            })
            .children(self.icon.map(sign))
            .child(text(self.label))
            .children(self.icon_after.map(sign))
            .children(ring(&focus, RADIUS_MD, border, window, cx));
        match self.name {
            Some(name) => button.named(name),
            None => button,
        }
    }
}

/// The × of what can be closed, `side` px across: 32 in a dialog.
pub fn close(
    id: impl Into<ElementId>,
    label: SharedString,
    side: f32,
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
        .aria_label(label)
        .track_focus(&focus)
        .relative()
        .flex_none()
        .size(px(side))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS))
        // For the ring, which is measured from inside of a border.
        .border(px(BORDER))
        .border_color(transparent_black())
        .text_size(px(side * 0.75))
        .line_height(px(side * 0.75))
        .text_color(colour(cx.colours().fg_muted))
        .hover(|it| it.text_color(colour(front)).bg(colour(behind)))
        .cursor_pointer()
        .on_click(press)
        .child("×")
        .children(ring(&focus, RADIUS, BORDER, window, cx))
}
