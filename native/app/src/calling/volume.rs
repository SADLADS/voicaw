//! How loud somebody is on this device (`UserVolumeMenu.jsx`), by who they are in a call.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, App, Bounds, ClickEvent, ClipboardItem, Context, DismissEvent,
    Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, MouseDownEvent, Pixels,
    Render, Role, SharedString, Stateful, Window, anchored, canvas, deferred, div, point,
    prelude::*, px,
};
use voicaw_client::theme::{DURATION_BASE, RADIUS_LG};
use voicaw_client::volumes::LOUDEST;

use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::named::Named;
use crate::slider::Slider;
use crate::ui::{colour, ease_out, lifted, placed, text};

const WIDTH: f32 = 260.;
/// From the window's edges.
const MARGIN: f32 = 8.;

pub struct VolumeMenu {
    person: i64,
    name: SharedString,
    /// Who it's about, or where the pointer was.
    by: Bounds<Pixels>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for VolumeMenu {}

/// Its slider's, so the arrow keys change it straight away.
impl Focusable for VolumeMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl VolumeMenu {
    /// Opens one, with the keyboard. `closes`: what's done when it's to go.
    pub fn open<V: 'static>(
        (person, name): (i64, SharedString),
        by: Bounds<Pixels>,
        closes: fn(&mut V, &Entity<Self>, &mut Window, &mut Context<V>),
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Entity<Self> {
        let menu = cx.new(|cx| Self::new(person, name, by, window, cx));
        cx.subscribe_in(&menu, window, move |this, menu, _: &DismissEvent, window, cx| {
            closes(this, menu, window, cx);
        })
        .detach();
        window.focus(&menu.focus_handle(cx), cx);
        menu
    }

    fn new(
        person: i64,
        name: SharedString,
        by: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                cx.emit(DismissEvent);
            }
        })
        .detach();
        cx.observe_window_bounds(window, |_, _, cx| cx.emit(DismissEvent)).detach();
        Self { person, name, by, bounds: Rc::default(), focus: cx.focus_handle() }
    }

    fn set(person: i64, volume: f32, cx: &mut App) {
        cx.change_settings(|settings| {
            let server = settings.server();
            settings.volumes.set(&server, person, volume);
        });
    }

    fn on_key(&mut self, key: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if key.keystroke.key == "escape" {
            cx.stop_propagation();
            cx.emit(DismissEvent);
        }
    }

    /// Words to press.
    fn small(
        id: &'static str,
        says: SharedString,
        is_disabled: bool,
        press: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let focus = own_focus(id.into(), window, cx).tab_stop(!is_disabled);
        let colours = cx.colours();
        div()
            .id(id)
            .named(id)
            .role(Role::Button)
            .aria_label(says.clone())
            .track_focus(&focus)
            .relative()
            .py(px(4.))
            .text_size(px(13.))
            .underline()
            .map(|it| match is_disabled {
                true => it.text_color(colour(colours.fg_muted)).opacity(0.6),
                false => {
                    it.text_color(colour(colours.fg)).cursor_pointer().on_click(cx.listener(press))
                }
            })
            .child(text(says))
            .children(ring(&focus, 0., 0., window, cx))
    }
}

impl Render for VolumeMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let person = self.person;
        let volume = cx.settings().volumes.of(&cx.settings().server(), person);
        let percent = (volume * 100.).round();
        let slider = Slider::new(
            "volume",
            cx.t("voice.userVolume.title"),
            0. ..=LOUDEST * 100.,
            1.,
            percent,
            move |percent, _, cx| Self::set(person, percent.round() / 100., cx),
        );
        let reset =
            move |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                Self::set(person, 1., cx);
                // It has nothing more to do.
                window.focus(&this.focus, cx);
            };
        let copy = |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            cx.write_to_clipboard(ClipboardItem::new_string(this.person.to_string()));
            cx.emit(DismissEvent);
        };
        let label = cx.t("voice.userVolume.reset");
        let reset = Self::small("reset-volume", label, volume == 1., reset, window, cx);
        let label = cx.t("common.copyId.user");
        let copy = Self::small("copy-person", label, false, copy, window, cx);
        let colours = cx.colours();
        let says = cx.t_with("voice.userVolume.percent", &[("percent", &percent)]);
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colour(colours.fg_muted))
            .child(text(cx.t("voice.userVolume.title")))
            .child(text(says));
        let this = cx.weak_entity();
        let presses = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |press: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() {
                        // Gone with it.
                        let _ = this.update(cx, |this, cx| {
                            if !this.bounds.get().contains(&press.position) {
                                cx.emit(DismissEvent);
                            }
                        });
                    }
                });
            },
        );
        let menu = div()
            .id("volume-menu")
            .named("volume-menu")
            .role(Role::Dialog)
            .aria_label(cx.t_with("voice.userVolume.dialogLabel", &[("name", &self.name)]))
            .on_key_down(cx.listener(Self::on_key))
            .occlude()
            .w(px(WIDTH))
            .pt(px(10.))
            .px(px(12.))
            .pb(px(12.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS_LG))
            .bg(colour(colours.popup))
            .text_color(colour(colours.fg))
            .shadow(lifted(colours))
            .child(placed(&self.bounds))
            .child(
                div()
                    .mb(px(8.))
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(self.name.clone())),
            )
            .child(head)
            .child(div().mt(px(8.)).mb(px(10.)).flex().child(slider.focus(&self.focus)))
            .child(div().flex().justify_between().gap(px(12.)).child(reset).child(copy))
            .child(presses)
            .with_animation(
                "comes",
                Animation::new(Duration::from_secs_f32(DURATION_BASE / 1000.))
                    .with_easing(ease_out),
                |it, done| it.opacity(done).top(px(-4. * (1. - done))),
            );
        // Under them, or right where the pointer was.
        let gap = if self.by.size.height > px(0.) { px(6.) } else { px(0.) };
        let over = anchored()
            .attach(self.by, Anchor::BottomLeft)
            .anchor(Anchor::TopLeft)
            .offset(point(px(0.), gap))
            .snap_to_window_with_margin(px(MARGIN));
        deferred(over.child(div().relative().child(menu))).with_priority(1)
    }
}
