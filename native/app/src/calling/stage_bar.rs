//! The bar along somebody's screen or camera: whose it is, who else watches, how loud it is, zooming, how much of it comes, full
//! screen and closing it.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, FocusHandle, FontWeight, KeyDownEvent,
    MouseButton, Role, SharedString, Stateful, Toggled, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px, relative,
};
use voicaw_call::What;
use voicaw_client::settings::ViewQuality;
use voicaw_client::volumes::LOUDEST;
use voicaw_client::zoom::{MOST, STEP, Screen};

use super::controls::sign;
use super::face::{Face, face};
use super::room::Now;
use super::route_of;
use super::stage::{Popup, Spot, StageView};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::pages;
use crate::scroll::{Bar, scrolls};
use crate::slider::Slider;
use crate::spaced::spaced;
use crate::ui::{Moves, TEXT, colour, falls, moving, text, tip, under_pointer};
use crate::voice::tabular;

/// Of a round button.
const SIDE: f32 = 32.;
const SMALL_SIDE: f32 = 28.;
/// How long a slider is once it's there.
const LONG: f32 = 90.;
const SMALL_LONG: f32 = 70.;
/// How many who watch are shown on the button.
const PICTURES: usize = 3;
/// How far the zoom's slider goes for each time it's twice as large.
const TWICE: f32 = 100.;

/// CSS's `ease`.
const fn within(ms: u64) -> Moves {
    Moves { lasts: std::time::Duration::from_millis(ms), ease: [0.25, 0.1, 0.25, 1.] }
}

/// For whatever's sent just now: a screen.
pub fn live(cx: &App) -> Div {
    let colours = cx.colours();
    div()
        .flex_none()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(colour(colours.danger))
        .text_color(colour(colours.on_accent))
        .text_size(px(10.))
        .line_height(relative(1.4))
        .font_weight(FontWeight::BOLD)
        .child(spaced(cx.t("voice.stream.live").to_uppercase(), px(0.3)))
}

/// One of the round ones.
fn round(
    (id, path, side): (&'static str, &'static str, f32),
    says: SharedString,
    is_disabled: bool,
    focus: Option<&FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = focus.cloned().unwrap_or_else(|| own_focus(ElementId::from(id), window, cx));
    let focus = focus.tab_stop(!is_disabled);
    div()
        .id(id)
        .named(id)
        .role(Role::Button)
        .aria_label(says.clone())
        .tooltip(tip(says))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .size(px(side))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::black().opacity(0.5))
        .hover(|it| it.bg(gpui::black().opacity(0.8)))
        .map(|it| if is_disabled { it.opacity(0.5) } else { it.cursor_pointer() })
        .child(under_pointer())
        .child(sign(path, TEXT).text_color(gpui::white()))
        .children(ring(&focus, side / 2., 0., window, cx))
}

/// Something in it has the keyboard.
fn is_used(within: &FocusHandle, window: &Window, cx: &App) -> bool {
    within.contains_focused(window, cx) && !within.is_focused(window)
}

/// A slider beside its button, as long as `open` says, from 0 to 1.
fn beside(
    slider: Slider,
    says: SharedString,
    id: &'static str,
    (open, long): (f32, f32),
) -> Stateful<Div> {
    let place = div().id(id).tooltip(tip(says)).flex_none().w(px(long * open)).flex();
    place.opacity(open).when(open > 0., |it| it.child(slider))
}

fn heading(words: SharedString, cx: &App) -> Div {
    div()
        .px(px(6.))
        .py(px(4.))
        .text_color(colour(cx.colours().fg_muted))
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .child(text(words))
}

/// Over the bar.
fn popup(id: &'static str, cx: &App) -> Stateful<Div> {
    let colours = cx.colours();
    div()
        .id(id)
        .named(id)
        .absolute()
        .bottom(px(SIDE + 6.))
        .rounded(px(8.))
        .bg(colour(colours.popup))
        .text_color(colour(colours.fg))
        .font_weight(FontWeight::NORMAL)
        .shadow(vec![falls(colours.popup_shadow, 8., 24.)])
        .occlude()
        // Its button keeps the keyboard, and it's open for as long.
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
}

impl StageView {
    fn toggle(&mut self, popup: Popup, cx: &mut Context<Self>) {
        self.open = if self.open == Some(popup) { None } else { Some(popup) };
        cx.notify();
    }

    /// There's less room in the corner.
    fn is_small(&self) -> bool {
        self.spot == Spot::Corner
    }

    /// Of its round buttons.
    fn side(&self) -> f32 {
        if self.is_small() { SMALL_SIDE } else { SIDE }
    }

    fn is_deafened(cx: &App) -> bool {
        cx.settings().muting.is_deafened()
    }

    /// Of the screen, or of whoever's camera it is, as that has no sound of its own.
    fn volume(&self, cx: &App) -> f32 {
        let settings = cx.settings();
        let volumes = match self.what {
            What::Camera => &settings.volumes,
            _ => &settings.stream_volumes,
        };
        self.who.parse().map_or(1., |who| volumes.of(&settings.server(), who))
    }

    fn set_volume(&self, volume: f32, cx: &mut App) {
        let Ok(who) = self.who.parse() else { return };
        cx.change_settings(|settings| {
            let server = settings.server();
            let volumes = match self.what {
                What::Camera => &mut settings.volumes,
                _ => &mut settings.stream_volumes,
            };
            volumes.set(&server, who, volume);
        });
    }

    fn sound(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (volume, is_deafened) = (self.volume(cx), Self::is_deafened(cx));
        if volume > 0. {
            self.loud = volume;
        }
        let is_silent = is_deafened || volume == 0.;
        let (toggles, slides) = match (self.what, is_silent) {
            (What::Camera, false) => ("voice.camera.mute", "voice.camera.volume"),
            (What::Camera, true) => ("voice.camera.unmute", "voice.camera.volume"),
            (_, false) => ("voice.stream.mute", "voice.stream.volume"),
            (_, true) => ("voice.stream.unmute", "voice.stream.volume"),
        };
        let says = cx.t(if is_deafened { "voice.stream.deafened" } else { toggles });
        let path = if is_silent { icon::VOLUME_XMARK } else { icon::VOLUME_HIGH };
        let press = cx.listener(move |this, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            if !is_deafened {
                this.set_volume(if volume == 0. { this.loud } else { 0. }, cx);
            }
        });
        let button = round(("stage-mute", path, self.side()), says, is_deafened, None, window, cx)
            .aria_label(cx.t(toggles))
            .aria_toggled(if volume == 0. { Toggled::True } else { Toggled::False })
            .on_click(press);
        let long = if self.is_small() { SMALL_LONG } else { LONG };
        let within_it = own_focus("stage-sound".into(), window, cx);
        let is_open = self.is_over_volume || is_used(&within_it, window, cx);
        let open =
            moving("stage-volume-open", f32::from(u8::from(is_open)), within(150), window, cx);
        let percent = (volume * 100.).round();
        let this = cx.weak_entity();
        let change = move |percent: f32, _: &mut Window, cx: &mut App| {
            if let Some(this) = this.upgrade() {
                this.update(cx, |this, cx| this.set_volume(percent.round() / 100., cx));
            }
        };
        let range = 0. ..=LOUDEST * 100.;
        let slider = Slider::new("stage-volume", cx.t(slides), range, 1., percent, change);
        let says = cx.t_with("voice.stream.percent", &[("percent", &percent)]);
        div()
            .id("stage-sound")
            .track_focus(&within_it)
            .flex()
            .items_center()
            .gap(px(6.))
            .on_hover(cx.listener(|this, is_over, _, cx| {
                this.is_over_volume = *is_over;
                cx.notify();
            }))
            .child(button)
            .child(beside(slider.disabled(is_deafened), says, "stage-volume-place", (open, long)))
    }

    /// Shows how large it is, and shows all of it again.
    fn percent(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if !Screen::is_zoomed(&self.view) {
            return None;
        }
        let percent = (self.view.scale * 100.).round();
        let focus = own_focus("stage-whole".into(), window, cx).tab_stop(true);
        let label = cx.t("voice.stream.zoomReset");
        let button = div()
            .id("stage-whole")
            .named("stage-whole")
            .role(Role::Button)
            .aria_label(label.clone())
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .h(px(28.))
            .px(px(8.))
            .rounded(px(14.))
            .flex()
            .items_center()
            .bg(gpui::black().opacity(0.5))
            .hover(|it| it.bg(gpui::black().opacity(0.8)))
            .text_size(px(12.8))
            .font_features(tabular())
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.zoom_to(1., true, cx);
            }))
            .child(under_pointer())
            .child(text(cx.t_with("voice.stream.percent", &[("percent", &percent)])))
            .children(ring(&focus, 14., 0., window, cx));
        Some(button)
    }

    fn zoom(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let scale = self.view.scale;
        let mut step = |id, path, says, is_disabled: bool, by: f32| {
            let press = cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                if !is_disabled {
                    this.zoom_to(this.view.scale * by, true, cx);
                }
            });
            round((id, path, SIDE), cx.t(says), is_disabled, None, window, cx).on_click(press)
        };
        let out = step(
            "stage-smaller",
            icon::MAGNIFYING_GLASS_MINUS,
            "voice.stream.zoomOut",
            !Screen::is_zoomed(&self.view),
            1. / STEP,
        );
        let into = step(
            "stage-larger",
            icon::MAGNIFYING_GLASS_PLUS,
            "voice.stream.zoomIn",
            scale >= MOST * 0.999,
            STEP,
        );
        let within_it = own_focus("stage-zoom".into(), window, cx);
        let is_open = self.is_over_zoom || is_used(&within_it, window, cx);
        let open = moving("stage-zoom-open", f32::from(u8::from(is_open)), within(150), window, cx);
        let this = cx.weak_entity();
        let change = move |to: f32, _: &mut Window, cx: &mut App| {
            if let Some(this) = this.upgrade() {
                this.update(cx, |this, cx| this.zoom_to((to.round() / TWICE).exp2(), false, cx));
            }
        };
        let (range, at) = (0. ..=MOST.log2() * TWICE, (scale.log2() * TWICE).round());
        let slider = Slider::new("stage-scale", cx.t("voice.stream.zoom"), range, 1., at, change);
        let percent = (scale * 100.).round();
        let says = cx.t_with("voice.stream.zoomPercent", &[("percent", &percent)]);
        div()
            .id("stage-zoom")
            .track_focus(&within_it)
            .flex()
            .items_center()
            .gap(px(6.))
            .on_hover(cx.listener(|this, is_over, _, cx| {
                this.is_over_zoom = *is_over;
                cx.notify();
            }))
            .child(out)
            .child(beside(slider, says, "stage-scale-place", (open, LONG)))
            .child(into)
            .children(self.percent(window, cx))
    }

    /// Nobody, while nobody else does.
    fn others(&self, now: &Now, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let home = self.home.clone();
        let watching: Vec<(i64, SharedString)> = now
            .others
            .iter()
            .filter(|one| one.id != self.who && one.watches.as_deref() == Some(&self.who))
            .filter_map(|one| Some((one.id.parse().ok()?, self.name_of(one, cx))))
            .collect();
        if watching.is_empty() {
            return None;
        }
        let picture =
            |one: &(i64, SharedString), side, window: &mut Window, cx: &mut Context<Self>| {
                let (id, name) = one;
                let how = Face { side, ring: 0., is_speaking: false };
                home.update(cx, |home, cx| face(*id, name, how, home, window, cx))
            };
        let is_small = self.is_small();
        let pictures: Vec<_> = watching
            .iter()
            .take(if is_small { 0 } else { PICTURES })
            .enumerate()
            .map(|(at, one)| {
                let line = div().absolute().inset(px(-2.)).rounded_full();
                let line = line.border_2().border_color(gpui::black().opacity(0.6));
                let place = div().relative().when(at > 0, |it| it.ml(px(-6.)));
                place.child(line).child(picture(one, 20., window, cx))
            })
            .collect();
        let list = (self.open == Some(Popup::Watchers)).then(|| {
            let title = cx.t("voice.stream.watchersTitle");
            let all: Vec<_> = watching
                .iter()
                .map(|one| {
                    let row = div().flex().items_center().gap(px(8.)).px(px(6.)).py(px(4.));
                    let name = div().min_w_0().truncate().child(text(one.1.clone()));
                    row.child(picture(one, 24., window, cx)).child(name)
                })
                .collect();
            let list = div()
                .id("stage-watching")
                .role(Role::List)
                .aria_label(title.clone())
                .max_h(px(220.))
                .p(px(6.))
                .child(heading(title, cx))
                .children(all);
            popup("stage-watching", cx).left_0().min_w(px(180.)).max_w(px(260.)).child(scrolls(
                "watching",
                &self.scroll,
                Bar::Page,
                list,
                window,
                cx,
            ))
        });
        let names: Vec<_> = watching.iter().map(|(_, name)| name.as_str()).collect();
        let count = watching.len();
        let names = names.join(", ");
        let label = cx.t_count("voice.stream.watchers", count as u64, &[("names", &names)]);
        let button = div()
            .id("stage-watchers")
            .named_as(|| format!("stage-watchers {names}"))
            .role(Role::Button)
            .aria_label(label.clone())
            .aria_expanded(list.is_some())
            .tooltip(tip(label))
            .track_focus(&self.watchers)
            .relative()
            .h(px(self.side()))
            .px(px(if is_small { 8. } else { 10. }))
            .rounded(px(SIDE / 2.))
            .flex()
            .items_center()
            .gap(px(if is_small { 4. } else { 6. }))
            .bg(gpui::black().opacity(0.5))
            .hover(|it| it.bg(gpui::black().opacity(0.8)))
            .text_size(px(13.6))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.toggle(Popup::Watchers, cx);
            }))
            .child(under_pointer())
            .child(sign(icon::EYE, 13.6).text_color(gpui::white()))
            .child(text(count.to_string()))
            .when(!is_small, |it| it.child(div().flex().children(pictures)))
            .children(ring(&self.watchers, SIDE / 2., 0., window, cx));
        Some(div().relative().flex_none().child(button).children(list))
    }

    fn quality(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let is_camera = self.what == What::Camera;
        let label = cx.t(if is_camera { "voice.camera.quality" } else { "voice.stream.quality" });
        let list = (self.open == Some(Popup::Quality)).then(|| self.qualities(label.clone(), cx));
        let button = ("stage-quality", icon::SLIDERS, SIDE);
        let button = round(button, label, false, Some(&self.quality), window, cx)
            .aria_expanded(list.is_some())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.toggle(Popup::Quality, cx);
            }))
            .on_key_down(cx.listener(|this, key: &KeyDownEvent, _, cx| {
                if key.keystroke.key == "escape" && this.open.take().is_some() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        div().relative().flex_none().child(button).children(list)
    }

    fn qualities(&self, label: SharedString, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_camera = self.what == What::Camera;
        let now = cx.settings().view_quality;
        let auto = if is_camera {
            "voice.camera.qualityHints.auto"
        } else {
            "voice.stream.qualityHints.auto"
        };
        let low = if is_camera {
            "voice.camera.qualityHints.low"
        } else {
            "voice.stream.qualityHints.low"
        };
        let all = [
            (ViewQuality::Auto, "stage-auto", "voice.stream.qualities.auto", auto),
            (ViewQuality::Low, "stage-low", "voice.stream.qualities.low", low),
        ];
        let all: Vec<_> = all
            .into_iter()
            .map(|(quality, id, name, hint)| self.one_quality(quality, now, (id, name, hint), cx))
            .collect();
        let colours = cx.colours();
        let comes = self.natural.map(|(width, height)| {
            let says = [("width", &width as &dyn std::fmt::Display), ("height", &height)];
            div()
                .mt(px(4.))
                .pt(px(4.))
                .px(px(6.))
                .text_color(colour(colours.fg_muted))
                .text_size(px(12.8))
                .child(text(cx.t_with("voice.stream.receiving", &says)))
        });
        popup("stage-qualities", cx)
            .role(Role::Menu)
            .aria_label(label.clone())
            .right_0()
            .w(px(260.))
            .p(px(6.))
            .child(heading(label, cx))
            .children(all)
            .children(comes)
    }

    fn one_quality(
        &self,
        quality: ViewQuality,
        now: ViewQuality,
        (id, name, hint): (&'static str, &'static str, &'static str),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let is_chosen = quality == now;
        let colours = cx.colours();
        let (accent, on_accent) = (colour(colours.accent), colour(colours.on_accent));
        let check = is_chosen.then(|| {
            let check = sign(icon::CHECK, TEXT).text_color(accent);
            check.group_hover(id, move |it| it.text_color(on_accent))
        });
        let (name, hint) = (cx.t(name), cx.t(hint));
        div()
            .id(id)
            .named(id)
            .group(id)
            .role(Role::MenuItemRadio)
            .aria_label(name.clone())
            .aria_toggled(if is_chosen { Toggled::True } else { Toggled::False })
            .w_full()
            .p(px(6.))
            .rounded(px(4.))
            .flex()
            .items_start()
            .gap(px(8.))
            .cursor_pointer()
            .hover(move |it| it.bg(accent).text_color(on_accent))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                cx.change_settings(|settings| settings.view_quality = quality);
                this.open = None;
                cx.notify();
            }))
            .child(div().flex_none().w(px(16.)).h(relative(1.)).pt(px(4.)).children(check))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(text(name)))
                    .child(
                        div()
                            .text_size(px(12.8))
                            .text_color(colour(colours.fg_muted))
                            .group_hover(id, move |it| it.text_color(on_accent))
                            .child(text(hint)),
                    ),
            )
    }

    /// To the call from the corner, to where else it can be, and out of it.
    fn ways(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        type Press = fn(&mut StageView, &mut Window, &mut Context<StageView>);
        let to_call: Press = |this, _, cx| {
            let call = this.calling.read(cx).calls().now();
            if let Some(call) = call {
                pages::go(route_of(&call.with), cx);
            }
        };
        let out: Press = |this, window, cx| {
            let is_on_page = this.spot == Spot::Page;
            this.calling.update(cx, |calling, cx| {
                calling.set_in_window(true, cx);
                if is_on_page {
                    calling.keep_keyboard(window, cx);
                }
            });
        };
        let close: Press = |this, _, cx| {
            let is_camera = this.what == What::Camera;
            this.calling.update(cx, |calling, cx| match is_camera {
                true => calling.focus(None, cx),
                false => calling.watch(None, cx),
            });
        };
        let closes = match self.what {
            What::Camera if self.spot == Spot::Page => "voice.camera.backToEveryone",
            What::Camera => "voice.camera.close",
            _ => "voice.stream.stopWatching",
        };
        let there: (_, _, _, Press) = match self.spot {
            Spot::Window => (
                "stage-back",
                icon::DOWN_LEFT_AND_UP_RIGHT_TO_CENTER,
                "voice.stream.bringBack",
                |this, _, cx| {
                    this.calling.update(cx, |calling, cx| calling.set_in_window(false, cx));
                },
            ),
            _ => ("stage-out", icon::UP_RIGHT_FROM_SQUARE, "voice.stream.popOut", out),
        };
        let open = ("stage-open", icon::ARROW_RIGHT, "voice.stream.openCall", to_call);
        let full: (_, _, _, Press) =
            ("stage-full", icon::EXPAND, "voice.stream.fullScreen", Self::toggle_full);
        let (first, last) = if self.is_small() { (Some(open), None) } else { (None, Some(full)) };
        first
            .into_iter()
            .chain([there])
            .chain(last)
            .chain([("stage-close", icon::XMARK, closes, close)])
            .map(|(id, path, says, press)| {
                round((id, path, self.side()), cx.t(says), false, None, window, cx).on_click(
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        press(this, window, cx);
                    }),
                )
            })
            .collect()
    }

    /// What's along its bottom, and fades while nothing's done with it.
    pub(super) fn controls(
        &mut self,
        now: &Now,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_camera = self.what == What::Camera;
        let there = f32::from(u8::from(self.has_bar(window, cx)));
        let seen = moving("stage-bar", there, within(200), window, cx);
        let is_ours = self.is_ours(Some(now));
        let is_muted = is_camera && self.is_muted(now, cx);
        let muted = is_muted.then(|| {
            let says = cx.t("voice.camera.micOff");
            div()
                .id("stage-mic-off")
                .named("stage-mic-off")
                .role(Role::Image)
                .aria_label(says.clone())
                .tooltip(tip(says))
                .flex_none()
                .child(sign(icon::MICROPHONE_SLASH, TEXT).text_color(gpui::white()))
        });
        let whole = self.percent(window, cx).filter(|_| is_camera);
        let whole = whole.map(|it| div().absolute().right(px(10.)).bottom_full().child(it));
        let shade = linear_gradient(
            0.,
            linear_color_stop(gpui::black().opacity(0.7), 0.),
            linear_color_stop(gpui::black().opacity(0.), 1.),
        );
        let is_small = self.is_small();
        let name = match is_ours {
            true if is_camera => cx.t("voice.camera.yourCamera"),
            true => cx.t("voice.stream.yourStream"),
            false => self.name(Some(now), cx),
        };
        let called = div()
            .id("stage-name")
            .when(is_small, |it| it.tooltip(tip(name.clone())).text_size(px(13.6)))
            .flex_1()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .child(text(name));
        let gap = px(if is_small { 4. } else { 8. });
        let buttons = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(gap)
            .children(muted)
            .children(self.others(now, window, cx).filter(|_| !is_camera))
            // We don't hear ourselves, and it doesn't come from anywhere.
            .when(!is_ours, |it| it.child(self.sound(window, cx)))
            .when(!is_camera && !is_small, |it| it.child(self.zoom(window, cx)))
            .when(!is_small && !is_ours, |it| it.child(self.quality(window, cx)))
            .children(self.ways(window, cx))
            // The corner isn't dragged by them.
            .when(is_small, |it| {
                it.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            });
        let row = div()
            .flex()
            .items_center()
            .gap(gap)
            .when(!is_camera && !is_small, |it| it.child(live(cx)))
            .child(called)
            .child(buttons);
        div()
            .id("stage-bar")
            .track_focus(&self.bar)
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .map(|it| match is_small {
                true => it.pt(px(16.)).px(px(6.)).pb(px(6.)),
                false => it.pt(px(24.)).px(px(10.)).pb(px(8.)),
            })
            .bg(shade)
            .when(!is_small, |it| it.cursor_default())
            .opacity(seen)
            .on_hover(cx.listener(|this, is_over, _, cx| {
                this.is_over_bar = *is_over;
                cx.notify();
            }))
            .when(seen > 0., |it| it.named("stage-bar").absolute())
            .child(row)
            .children(whole)
            .into_any_element()
    }
}
