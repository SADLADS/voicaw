//! Choosing on a form: a switch with what it does under it (`.role-toggle`), and one of several (`.form-select`).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ElementId, FocusHandle, FontWeight, KeyDownEvent, PathBuilder, Pixels,
    Role, SharedString, Window, accesskit::Toggled, canvas, div, point, prelude::*, px,
};
use voicaw_client::theme::{RADIUS_MD, Theme};

use crate::button::ring;
use crate::form::{dot, tick};
use crate::look::Looks;
use crate::menu::{self, Entry, Item};
use crate::named::Named;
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
    is_large: bool,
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
        Self { id, is_on, title, hint, focus, is_disabled: false, is_large: false, change }
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    /// In a page's own size, not a form's.
    pub fn large(mut self) -> Self {
        self.is_large = true;
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colours = cx.colours();
        let focus = self.focus.tab_stop(!self.is_disabled);
        let tick = div().flex_none().mt(px(4.)).when(self.is_disabled, |it| it.opacity(0.5));
        let tick = tick.child(self::tick(self.is_on, 16., &focus, window, cx));
        let (size, high) = if self.is_large { (16., 24.) } else { (15., 22.) };
        let title = div().text_size(px(size)).line_height(px(high)).font_weight(FontWeight::BOLD);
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
            .children((!self.hint.is_empty()).then(|| hint.child(text(self.hint.clone()))));
        let (is_on, change) = (self.is_on, self.change);
        div()
            .id(self.id)
            .role(Role::CheckBox)
            .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
            .aria_label(format!("{} {}", self.title, self.hint).trim_end())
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
    /// In the composer's look, and whether something's wrong with it.
    in_composer: Option<bool>,
    /// Over some of the options, and over which.
    titles: Vec<(usize, SharedString)>,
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
        Self {
            id,
            label,
            options,
            chosen,
            focus,
            is_disabled: false,
            is_small: false,
            in_composer: None,
            titles: Vec::new(),
            choose,
        }
    }

    /// As what a command asks for (`.command-option-input`).
    pub fn in_composer(mut self, is_wrong: bool) -> Self {
        self.in_composer = Some(is_wrong);
        self.small()
    }

    /// `titles`: over some of the options, each with the one it's right over.
    pub fn titled(mut self, titles: Vec<(usize, SharedString)>) -> Self {
        self.titles = titles;
        self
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
        let line = match self.in_composer {
            Some(true) => colours.danger,
            _ if focus.is_focused(window) => colours.accent,
            Some(false) => colours.border_light,
            None => colours.border_dark,
        };
        // Bootstrap's own, by whether the theme is a light one.
        let is_light = matches!(cx.theme(), Theme::Light | Theme::Slack);
        let shade = gpui::rgb(if is_light { 0x34_3a40 } else { 0xde_e2e6 });
        // There it's the browser's: smaller, and as the words are.
        let (side, thick, shade) = match self.in_composer {
            Some(_) => (10., 2., colour(colours.fg)),
            None => (12., 1.5, shade.into()),
        };
        let arrow = canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, (), window, _| {
                let at =
                    |x: f32, y: f32| bounds.origin + point(px(side / 16. * x), px(side / 16. * y));
                let mut arrow = PathBuilder::stroke(px(thick));
                arrow.move_to(at(2., 5.));
                arrow.line_to(at(8., 11.));
                arrow.line_to(at(14., 5.));
                if let Ok(arrow) = arrow.build() {
                    window.paint_path(arrow, shade);
                }
            },
        );
        // Beside the words, beside the arrow, and over both.
        let (left, right, over) = match (self.in_composer, self.is_small) {
            (Some(_), _) => (12., 2., 4.5),
            (None, true) => (8., 14., 5.),
            (None, false) => (12., 14., 6.),
        };
        let shown = self.options.get(self.chosen).cloned().unwrap_or_default();
        let (label, options, chosen, choose) =
            (self.label.clone(), self.options, self.chosen, self.choose);
        let titles = self.titles;
        let opens = {
            let place = place.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let entries = options.iter().enumerate().flat_map(|(at, name)| {
                    let title = titles.iter().find(|(over, _)| *over == at);
                    let title = title.map(|(_, title)| Entry::Words(None, title.clone()));
                    let choose = choose.clone();
                    let item = Item::new(name.clone()).chosen(at == chosen);
                    let item = item.on_pick(move |window, cx| choose(at, window, cx));
                    title.into_iter().chain([Entry::from(item)])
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
            .pl(px(left))
            .pr(px(right))
            .py(px(over))
            .when(self.in_composer.is_some(), |it| it.min_h(px(32.)))
            .border_1()
            .border_color(colour(line))
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.bg_base))
            .line_height(px(if self.is_small { 21. } else { 24. }))
            .when(self.is_small, |it| it.text_size(px(14.)))
            .child(placed(&place))
            .child(div().min_w_0().truncate().child(text(shown)))
            .child(arrow.flex_none().size(px(side)))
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

/// One of several, each on a line of its own (`.channel-type-choice`).
#[derive(IntoElement)]
pub struct Lines {
    id: &'static str,
    label: SharedString,
    /// What each is called, and what's shown of it.
    options: Vec<(SharedString, AnyElement)>,
    chosen: usize,
    focus: FocusHandle,
    choose: Choose,
}

impl Lines {
    pub fn new(
        id: &'static str,
        label: SharedString,
        options: Vec<(SharedString, AnyElement)>,
        chosen: usize,
        focus: &FocusHandle,
        choose: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        let (focus, choose) = (focus.clone(), Rc::new(choose));
        Self { id, label, options, chosen, focus, choose }
    }
}

impl RenderOnce for Lines {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, label, options, chosen, focus, choose } = self;
        let colours = cx.colours();
        let count = options.len();
        let by_key = choose.clone();
        let lines = options.into_iter().enumerate().map(|(at, (name, inside))| {
            let is_chosen = at == chosen;
            let behind = if is_chosen { colours.bg_elevated_hover } else { colours.bg_subtle };
            let (focus, choose) = (focus.clone(), choose.clone());
            let ring = is_chosen.then_some(&focus);
            let dot = dot(is_chosen, 13., ring, window, cx);
            div()
                .id((id, at))
                .named_as(|| format!("{id} {name}"))
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(if is_chosen { Toggled::True } else { Toggled::False })
                .flex()
                .items_center()
                .gap(px(10.))
                // Half a pixel would be left out of its line.
                .h(px(42.5))
                .px(px(12.))
                .rounded(px(6.))
                .bg(colour(behind))
                .text_size(px(15.))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    window.focus(&focus, cx);
                    choose(at, window, cx);
                })
                .child(dot)
                .child(inside)
        });
        let lines: Vec<_> = lines.collect();
        div()
            .id(id)
            .role(Role::RadioGroup)
            .aria_label(label)
            // All of them are one stop for Tab.
            .track_focus(&focus.tab_stop(true))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let to = match event.keystroke.key.as_str() {
                    "down" | "right" => (chosen + 1) % count,
                    "up" | "left" => (chosen + count - 1) % count,
                    _ => return,
                };
                cx.stop_propagation();
                by_key(to, window, cx);
            })
            .flex()
            .flex_col()
            .gap(px(6.))
            .children(lines)
    }
}
