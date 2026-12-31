//! What's pressed in a call: muting and deafening (`VoiceControls.jsx`), which works without one too, and holding to talk
//! (`PushToTalkButton.jsx`).

use gpui::{
    App, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight, Hsla, KeyDownEvent, KeyUpEvent,
    MouseButton, Render, Role, SharedString, Stateful, Svg, Toggled, Window, div, prelude::*, px,
};
use voicaw_client::theme::{Colours, RADIUS_MD};
use voicaw_screen::Unhooked;

use super::room::{Stage, Trouble, Unshared};
use super::{Calling, screen_picker, toggle_deafened, toggle_silent};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, icon, text, tip};

/// Where it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// Under the list.
    Small,
    /// There too, as wide as it's given.
    Wide,
    /// Over a chat.
    Round,
}

impl Size {
    fn side(self) -> f32 {
        match self {
            Self::Small | Self::Wide => 32.,
            Self::Round => 52.,
        }
    }

    fn sign(self) -> f32 {
        match self {
            Self::Small => 17.,
            Self::Wide => 15.,
            Self::Round => 20.,
        }
    }

    fn radius(self) -> f32 {
        match self {
            Self::Small => 6.,
            Self::Wide => RADIUS_MD,
            Self::Round => 26.,
        }
    }

    pub fn colours(self, cx: &App) -> &'static Colours {
        match self {
            Self::Small | Self::Wide => cx.side_colours(),
            Self::Round => cx.colours(),
        }
    }
}

/// How a button looks, and how it does under the pointer.
pub struct Shades {
    pub front: Hsla,
    pub behind: Option<Hsla>,
    pub front_under: Hsla,
    pub behind_under: Hsla,
}

/// As high as letters of that size.
pub fn sign(path: &'static str, size: f32) -> Svg {
    icon(path).size(px(size * icon::wide(path)))
}

/// One with only a sign on it.
pub fn button(
    (id, path): (&'static str, &'static str),
    says: SharedString,
    size: Size,
    shades: Shades,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    let Shades { front, behind, front_under, behind_under } = shades;
    let sign = sign(path, size.sign()).text_color(front);
    div()
        .id(id)
        .named(id)
        .group(id)
        .role(Role::Button)
        .aria_label(says.clone())
        .tooltip(tip(says))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .size(px(size.side()))
        .when(size == Size::Wide, |it| it.w_full())
        .rounded(px(size.radius()))
        .flex()
        .items_center()
        .justify_center()
        .when_some(behind, |it, behind| it.bg(behind))
        .hover(move |it| it.bg(behind_under))
        .cursor_pointer()
        .on_click(press)
        .child(sign.group_hover(id, move |it| it.text_color(front_under)))
        .children(ring(&focus, size.radius(), 0., window, cx))
}

/// Whether we're heard, and hear the others.
pub fn toggles(size: Size, window: &mut Window, cx: &mut App) -> [Stateful<Div>; 2] {
    let muting = cx.settings().muting;
    let (is_silent, is_deafened) = (muting.is_silent(), muting.is_deafened());
    let colours = size.colours(cx);
    let shades = |is_off| {
        let (danger, muted) = (colour(colours.danger_text), colour(colours.fg_muted));
        let usual = if size == Size::Small { muted } else { colour(colours.fg) };
        Shades {
            front: if is_off { danger } else { usual },
            behind: (size == Size::Round).then(|| colour(colours.bg_elevated)),
            front_under: if is_off { danger } else { colour(colours.fg) },
            behind_under: colour(colours.bg_elevated_hover),
        }
    };
    let pressed = |is_off| if is_off { Toggled::True } else { Toggled::False };
    let says = cx.t(if is_silent { "common.unmute" } else { "common.mute" });
    let path = if is_silent { icon::MICROPHONE_SLASH } else { icon::MICROPHONE };
    let id = if size == Size::Small { "mute" } else { "call-mute" };
    let press = |_: &ClickEvent, _: &mut Window, cx: &mut App| toggle_silent(cx);
    let mute = button((id, path), says, size, shades(is_silent), press, window, cx);
    let says = if is_deafened { "voice.controls.undeafen" } else { "voice.controls.deafen" };
    let path = match (is_deafened, size) {
        (false, _) => icon::HEADPHONES,
        (true, Size::Small | Size::Wide) => icon::HEADPHONES_SLASH,
        (true, Size::Round) => icon::HEADPHONES_SLASH_LARGE,
    };
    let id = if size == Size::Small { "deafen" } else { "call-deafen" };
    let press = |_: &ClickEvent, _: &mut Window, cx: &mut App| toggle_deafened(cx);
    let deafen = button((id, path), cx.t(says), size, shades(is_deafened), press, window, cx);
    [mute.aria_toggled(pressed(is_silent)), deafen.aria_toggled(pressed(is_deafened))]
}

/// One that's green while something of ours is sent.
fn sends(
    (id, path): (&'static str, &'static str),
    says: &'static str,
    (size, is_on): (Size, bool),
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colours = size.colours(cx);
    let online = colour(colours.online);
    let elevated = colour(colours.bg_elevated);
    let under = colour(colours.bg_elevated_hover);
    let front = match (is_on, size) {
        (true, _) => online,
        (false, Size::Round) => colour(colours.fg),
        (false, _) => colour(colours.fg_muted),
    };
    let is_lit = is_on && size != Size::Round;
    let shades = Shades {
        front,
        behind: Some(if is_lit { online.opacity(0.16) } else { elevated }),
        front_under: if is_on { online } else { colour(colours.fg) },
        behind_under: if is_lit { online.opacity(0.16) } else { under },
    };
    button((id, path), cx.t(says), size, shades, press, window, cx).aria_toggled(if is_on {
        Toggled::True
    } else {
        Toggled::False
    })
}

/// Turns our camera on or off, while that can be done.
pub fn camera(
    calling: &Entity<Calling>,
    size: Size,
    window: &mut Window,
    cx: &mut App,
) -> Option<Stateful<Div>> {
    let now = calling.read(cx);
    if !now.has_camera_button() {
        return None;
    }
    let is_on = now.now().is_some_and(|now| now.has_camera);
    let says = if is_on { "voice.camera.stop" } else { "voice.camera.start" };
    let path = if is_on { icon::VIDEO } else { icon::VIDEO_SLASH };
    let id = if size == Size::Round { "call-camera" } else { "camera" };
    let calling = calling.clone();
    let press = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        calling.update(cx, |calling, _| calling.toggle_camera());
    };
    Some(sends((id, path), says, (size, is_on), press, window, cx))
}

/// Asks which screen or window is to be shared and how, or stops that (`ScreenShareButton.jsx`), while that can be done.
pub fn screen(
    calling: &Entity<Calling>,
    size: Size,
    window: &mut Window,
    cx: &mut App,
) -> Option<Stateful<Div>> {
    let now = calling.read(cx);
    if !now.has_screen_button() {
        return None;
    }
    let is_on = now.is_sharing();
    let says = if is_on { "voice.screenShare.stop" } else { "voice.screenShare.start" };
    let id = if size == Size::Round { "call-screen" } else { "screen" };
    let calling = calling.clone();
    let press = move |_: &ClickEvent, window: &mut Window, cx: &mut App| match is_on {
        true => calling.update(cx, |calling, _| calling.stop_sharing()),
        false => screen_picker::open(calling.clone(), window, cx),
    };
    Some(sends((id, icon::DISPLAY), says, (size, is_on), press, window, cx))
}

/// What of our screen couldn't be shared.
pub fn screen_words(what: Unshared) -> &'static str {
    match what {
        Unshared::Screen => "voice.errors.screenShareFailed",
        Unshared::Sound => "voice.errors.streamSoundFailed",
        Unshared::Game(Unhooked::Elevated) => "voice.errors.gameCaptureElevated",
        Unshared::Game(Unhooked::Blocked) => "voice.errors.gameCaptureBlocked",
        Unshared::Game(Unhooked::Unsupported) => "voice.errors.gameCaptureUnsupported",
        Unshared::Game(Unhooked::Failed) => "voice.errors.gameCaptureFailed",
        Unshared::Game(Unhooked::Lost) => "voice.errors.gameCaptureLost",
    }
}

/// Why our camera couldn't be turned on.
pub fn camera_words(why: Trouble) -> &'static str {
    match why {
        Trouble::Blocked => "voice.errors.cameraBlocked",
        Trouble::Missing => "voice.errors.noCamera",
        Trouble::Failed => "voice.errors.cameraFailed",
    }
}

/// Why our screen isn't shared, and why our camera isn't on.
pub fn troubles(calling: &Entity<Calling>, cx: &App) -> Vec<Stateful<Div>> {
    let calling = calling.read(cx);
    let screen = calling.screen_trouble().map(screen_words);
    let screen = screen.map(|words| ("screen-trouble", words));
    let camera = calling.camera_trouble().map(|why| ("camera-trouble", camera_words(why)));
    let row = |(id, words): (&'static str, &'static str)| {
        let words = cx.t(words);
        div()
            .id(id)
            .named(id)
            .role(Role::Alert)
            .aria_label(words.clone())
            .px(px(16.))
            .text_center()
            .text_color(colour(cx.colours().warning))
            .child(text(words))
    };
    screen.into_iter().chain(camera).map(row).collect()
}

/// The way into a call or a voice channel.
pub fn join(
    id: &'static str,
    (label, path): (SharedString, Option<&'static str>),
    is_disabled: bool,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus(id.into(), window, cx).tab_stop(!is_disabled);
    let colours = cx.colours();
    let (front, under) = (colour(colours.on_accent), colour(colours.success_hover));
    div()
        .id(id)
        .named(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .track_focus(&focus)
        .relative()
        .py(px(10.))
        .px(px(28.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .gap(px(4.))
        .bg(colour(colours.success))
        .hover(move |it| it.bg(under))
        .text_color(front)
        .text_size(px(15.))
        .line_height(px(23.))
        .font_weight(FontWeight::BOLD)
        .when(!is_disabled, |it| it.cursor_pointer().on_click(press))
        .children(path.map(|path| sign(path, 15.).text_color(front)))
        .child(text(label))
        .children(ring(&focus, 6., 0., window, cx))
}

/// Held to talk, for whoever talks that way: without a key for it, or while another one's easier. It lets go when it's
/// gone.
pub struct HoldToTalk {
    calling: Entity<Calling>,
    size: Size,
    is_held: bool,
    focus: FocusHandle,
}

impl HoldToTalk {
    pub fn new(
        calling: Entity<Calling>,
        size: Size,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&calling, |this, _, cx| {
            if !this.is_shown(cx) {
                this.hold(false, cx);
            }
            cx.notify();
        })
        .detach();
        let focus = cx.focus_handle().tab_stop(true);
        cx.on_blur(&focus, window, |this, _, cx| this.hold(false, cx)).detach();
        cx.on_release(|this, cx| this.hold(false, cx)).detach();
        Self { calling, size, is_held: false, focus }
    }

    pub fn is_shown(&self, cx: &App) -> bool {
        let calling = self.calling.read(cx);
        calling.is_held_to_talk() && calling.now().is_some_and(|now| now.stage == Stage::Connected)
    }

    fn hold(&mut self, is_held: bool, cx: &App) {
        if std::mem::replace(&mut self.is_held, is_held) != is_held {
            self.calling.read(cx).hold_button(is_held);
        }
    }

    fn is_its_key(key: &str) -> bool {
        matches!(key, "space" | "enter")
    }

    fn pressed(&mut self, key: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if Self::is_its_key(&key.keystroke.key) && !cx.settings().muting.is_silent() {
            cx.stop_propagation();
            self.hold(true, cx);
        }
    }

    fn let_go(&mut self, key: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if Self::is_its_key(&key.keystroke.key) {
            self.hold(false, cx);
        }
    }
}

impl Render for HoldToTalk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.is_shown(cx) {
            return div().into_any_element();
        }
        let (colours, size) = (self.size.colours(cx), self.size);
        let is_talking = self.calling.read(cx).now().is_some_and(|now| now.is_held);
        let is_disabled = cx.settings().muting.is_silent();
        let label = cx.t(match is_talking {
            true => "voice.pushToTalk.talking",
            false => "voice.pushToTalk.hold",
        });
        let says = if is_disabled { cx.t("voice.pushToTalk.muted") } else { label.clone() };
        let is_lit = is_talking && !is_disabled;
        let online = colour(colours.online);
        let usual = if size == Size::Small { colours.fg_muted } else { colours.fg };
        let front = if is_lit { online } else { colour(usual) };
        let behind = if is_lit { online.opacity(0.22) } else { colour(colours.bg_elevated) };
        let (front_under, behind_under) = match is_lit {
            true => (online, behind),
            false => (colour(colours.fg), colour(colours.bg_elevated_hover)),
        };
        let id = if size == Size::Small { "hold-to-talk" } else { "call-hold-to-talk" };
        let (high, radius, letters) = match size {
            Size::Small | Size::Wide => (36., RADIUS_MD, 15.),
            Size::Round => (52., 26., 20.),
        };
        let hold = |is_held| {
            cx.listener(move |this: &mut Self, _: &gpui::MouseDownEvent, _, cx| {
                this.hold(is_held, cx);
            })
        };
        let let_go =
            || cx.listener(|this: &mut Self, _: &gpui::MouseUpEvent, _, cx| this.hold(false, cx));
        div()
            .id(id)
            .named(id)
            .group(id)
            .role(Role::Button)
            .aria_label(label)
            .aria_toggled(if is_talking { Toggled::True } else { Toggled::False })
            .tooltip(tip(says))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::pressed))
            .on_key_up(cx.listener(Self::let_go))
            .relative()
            .flex_none()
            .h(px(high))
            .rounded(px(radius))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .map(|it| match size {
                Size::Small | Size::Wide => it.w_full().mt(px(6.)),
                Size::Round => it.px(px(20.)),
            })
            .bg(behind)
            .text_color(front)
            .map(|it| match is_disabled {
                true => it.opacity(0.5),
                false => it
                    .cursor_pointer()
                    .hover(move |it| it.bg(behind_under).text_color(front_under))
                    .on_mouse_down(MouseButton::Left, hold(true)),
            })
            .on_mouse_up(MouseButton::Left, let_go())
            .on_mouse_up_out(MouseButton::Left, let_go())
            .child(
                sign(icon::MICROPHONE, letters).text_color(front).when(!is_disabled, |it| {
                    it.group_hover(id, move |it| it.text_color(front_under))
                }),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(cx.t("voice.pushToTalk.short"))),
            )
            .children(ring(&self.focus, radius, 0., window, cx))
            .into_any_element()
    }
}
