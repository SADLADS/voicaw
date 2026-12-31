//! Choosing on a form: a switch with what it does under it (`.role-toggle`), and one of several (`.form-select`).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ElementId, FocusHandle, FontWeight, KeyDownEvent, PathBuilder, Pixels, Role,
    SharedString, Window, accesskit::Toggled, canvas, div, point, prelude::*, px,
};
use voicaw_client::theme::{RADIUS_MD, Theme};

use crate::button::ring;
use crate::form::tick;
use crate::look::Looks;
use crate::menu::{self, Entry, Item};
use crate::ui::{colour, placed, text};

type Change = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type Choose = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A box to tick, what it's for, and more about that.
#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    is_on: bool,
    title: SharedString,
    hint: SharedString,
    focus: FocusHandle,
    is_disabled: bool,
    change: Change,
}

impl Toggle {
    pub fn new(
        id: impl Into<ElementId>,
        is_on: bool,
        [title, hint]: [SharedString; 2],
        focus: &FocusHandle,
        change: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        let (id, focus, change) = (id.into(), focus.clone(), Rc::new(change));
        Self { id, is_on, title, hint, focus, is_disabled: false, change }
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colours = cx.colours();
        let focus = self.focus.tab_stop(!self.is_disabled);
        let tick = div().flex_none().mt(px(4.)).when(self.is_disabled, |it| it.opacity(0.5));
        let tick = tick.child(self::tick(self.is_on, 16., &focus, window, cx));
        let title = div().text_size(px(15.)).line_height(px(22.)).font_weight(FontWeight::BOLD);
        let hint = div()
            .mt(px(2.))
            // Half a pixel would be left out of each line.
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(colour(colours.fg_muted));
        let words = div()
            .flex_1()
            .min_w_0()
            .child(title.child(text(self.title.clone())))
            .child(hint.child(text(self.hint.clone())));
        let (is_on, change) = (self.is_on, self.change);
        div()
            .id(self.id)
            .role(Role::CheckBox)
            .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
            .aria_label(format!("{} {}", self.title, self.hint))
            .track_focus(&focus)
            .flex()
            .items_start()
            .gap(px(10.))
            .child(tick)
            .child(words)
            .when(!self.is_disabled, |it| {
                it.cursor_pointer().on_click(move |_, window, cx| change(!is_on, window, cx))
            })
    }
}

/// What's chosen, and the others once it's pressed.
#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    label: SharedString,
    options: Vec<SharedString>,
    chosen: usize,
    focus: FocusHandle,
    is_disabled: bool,
    is_small: bool,
    choose: Choose,
}

impl Select {
    pub fn new(
        id: impl Into<ElementId>,
        label: SharedString,
        options: Vec<SharedString>,
        chosen: usize,
        focus: &FocusHandle,
        choose: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        let (id, focus, choose) = (id.into(), focus.clone(), Rc::new(choose));
        Self { id, label, options, chosen, focus, is_disabled: false, is_small: false, choose }
    }

    /// As a smaller field.
    pub fn small(mut self) -> Self {
        self.is_small = true;
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colours = cx.colours();
        let focus = self.focus.tab_stop(!self.is_disabled);
        let place = window
            .use_keyed_state(self.id.clone(), cx, |_, _| Rc::new(Cell::<Bounds<Pixels>>::default()))
            .read(cx)
            .clone();
        let line = if focus.is_focused(window) { colours.accent } else { colours.border_dark };
        // Bootstrap's own, by whether the theme is a light one.
        let is_light = matches!(cx.theme(), Theme::Light | Theme::Slack);
        let shade = gpui::rgb(if is_light { 0x34_3a40 } else { 0xde_e2e6 });
        let arrow = canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, (), window, _| {
                let at = |x: f32, y: f32| bounds.origin + point(px(0.75 * x), px(0.75 * y));
                let mut arrow = PathBuilder::stroke(px(1.5));
                arrow.move_to(at(2., 5.));
                arrow.line_to(at(8., 11.));
                arrow.line_to(at(14., 5.));
                if let Ok(arrow) = arrow.build() {
                    window.paint_path(arrow, shade);
                }
            },
        );
        let shown = self.options.get(self.chosen).cloned().unwrap_or_default();
        let (label, options, chosen, choose) =
            (self.label.clone(), self.options, self.chosen, self.choose);
        let opens = {
            let place = place.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let entries = options.iter().enumerate().map(|(at, name)| {
                    let choose = choose.clone();
                    let item = Item::new(name.clone()).chosen(at == chosen);
                    Entry::from(item.on_pick(move |window, cx| choose(at, window, cx)))
                });
                let entries: Vec<_> = entries.collect();
                menu::open(label.clone(), place.get(), entries, window, cx);
            })
        };
        let by_key = opens.clone();
        div()
            .id(self.id)
            .role(Role::ComboBox)
            .aria_label(format!("{}: {shown}", self.label))
            .track_focus(&focus)
            .relative()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .pl(px(if self.is_small { 8. } else { 12. }))
            .pr(px(14.))
            .py(px(if self.is_small { 5. } else { 6. }))
            .border_1()
            .border_color(colour(line))
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.bg_base))
            .line_height(px(if self.is_small { 21. } else { 24. }))
            .when(self.is_small, |it| it.text_size(px(14.)))
            .child(placed(&place))
            .child(div().min_w_0().truncate().child(text(shown)))
            .child(arrow.flex_none().w(px(12.)).h(px(12.)))
            .children(ring(&focus, RADIUS_MD, 1., window, cx))
            .map(|it| match self.is_disabled {
                // As it is today, it only looks as if it could be.
                true => it,
                false => it
                    .cursor_pointer()
                    .on_click(move |_, window, cx| opens(window, cx))
                    // As in a browser: also with the arrows.
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "up" | "down") {
                            cx.stop_propagation();
                            by_key(window, cx);
                        }
                    }),
            })
    }
}
