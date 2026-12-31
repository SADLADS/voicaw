//! What forms are made of, as the browser and Bootstrap draw them: fields, checkboxes, and words with links in them.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, CursorStyle, DispatchPhase, Div, ElementId, Entity, FocusHandle,
    Focusable, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Pixels, Role, SharedString, Window, accesskit::Toggled, canvas, div, point,
    prelude::*, px, size,
};
use voicaw_client::{
    editor::{Field, OBJECT},
    i18n::Piece,
    theme::{Colour, DURATION_BASE, RADIUS_MD, Theme},
};

use crate::button::{own_focus, ring};
use crate::look::Looks;
use crate::message_box::MessageBox;
use crate::rich_text::{Look, Object, Paragraph, RichText};
use crate::ui::{Moves, TEXT, colour, moving};

const CHANGES: Moves =
    Moves { lasts: Duration::from_millis(DURATION_BASE as u64), ease: [0.23, 1., 0.32, 1.] };
/// Beside the text, inside the line round it, and above it.
const PADDING: (f32, f32) = (14., 8.);

/// A field that's `label`, and says so inside it until something's typed.
pub fn field(
    kind: Field,
    label: impl Into<SharedString>,
    max_length: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<MessageBox> {
    let label = label.into();
    filled(kind, [label.clone(), label], "", max_length, window, cx)
}

/// Likewise, one that says something else than what it's for (`hint`), and has a text already.
pub fn filled(
    kind: Field,
    [label, hint]: [SharedString; 2],
    text: &str,
    max_length: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<MessageBox> {
    cx.new(|cx| {
        let mut this = MessageBox::field(kind, text, max_length, label, hint, window, cx);
        this.set_padding(size(px(PADDING.0), px(PADDING.1)));
        this
    })
}

/// A smaller one (`.form-control-sm`), that says `hint` until something's typed.
pub fn small_field(
    kind: Field,
    label: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    max_length: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<MessageBox> {
    let (label, hint) = (label.into(), hint.into());
    cx.new(|cx| {
        let mut this = MessageBox::field(kind, "", max_length, label, hint, window, cx);
        this.set_padding(size(px(8.), px(4.)));
        this.set_text(px(14.), px(21.));
        this
    })
}

/// A field with the line round it (`.form-control`).
pub fn framed(field: &Entity<MessageBox>, window: &mut Window, cx: &mut App) -> Div {
    let behind = cx.colours().bg_elevated;
    within(field, (behind, behind), window, cx)
}

/// Likewise, with something at the end of it.
pub fn field_with(
    field: &Entity<MessageBox>,
    end: Option<impl IntoElement>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let behind = cx.colours().bg_elevated;
    around(field, (behind, behind), window, cx)
        .flex()
        .child(div().flex_1().min_w_0().child(field.clone()))
        .children(end)
}

/// On a dialog, where that one couldn't be seen.
pub fn framed_on_dialog(field: &Entity<MessageBox>, window: &mut Window, cx: &mut App) -> Div {
    let colours = cx.colours();
    within(field, (colours.border_dark, colours.bg_base), window, cx)
}

fn within(
    field: &Entity<MessageBox>,
    colours: (Colour, Colour),
    window: &mut Window,
    cx: &mut App,
) -> Div {
    around(field, colours, window, cx).child(field.clone())
}

fn around(
    field: &Entity<MessageBox>,
    (line, behind): (Colour, Colour),
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let id = ("framed", field.entity_id());
    let has_it = field.focus_handle(cx).is_focused(window);
    let at = moving(id, if has_it { 1. } else { 0. }, CHANGES, window, cx);
    let colours = cx.colours();
    let line = colour(line).blend(colour(colours.accent).opacity(at));
    div()
        .relative()
        .w_full()
        .border_1()
        .border_color(line)
        .rounded(px(RADIUS_MD))
        .bg(colour(behind))
}

/// One of several lines in `frame`, `rows` of them, made higher or lower by its corner (`resize: vertical`), but never lower than `lowest`.
pub fn framed_lines(
    frame: Div,
    field: &Entity<MessageBox>,
    rows: f32,
    lowest: f32,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    const BORDERS: f32 = 2.;
    let first = rows * TEXT * 1.5 + 2. * f32::from(field.read(cx).padding().height);
    let id = ("resized", field.entity_id());
    let height = window.use_keyed_state(id, cx, |_, cx| {
        field.update(cx, |field, cx| field.set_height(px(first), cx));
        Resized { height: first, held: None }
    });
    let shade = colour(cx.colours().fg_muted);
    let field = field.clone();
    let corner = canvas(
        |bounds, window, _| {
            window.insert_hitbox(bounds, gpui::HitboxBehavior::BlockMouseExceptScroll)
        },
        move |bounds, hitbox, window, _| {
            for long in [3., 7.] {
                let mut line = PathBuilder::stroke(px(1.));
                let corner = bounds.bottom_right() - point(px(2.), px(2.));
                line.move_to(corner - point(px(long), px(0.)));
                line.line_to(corner - point(px(0.), px(long)));
                if let Ok(line) = line.build() {
                    window.paint_path(line, shade);
                }
            }
            window.set_cursor_style(CursorStyle::ResizeUpDown, &hitbox);
            let pressed = height.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && event.button == MouseButton::Left
                    && hitbox.is_hovered(window)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    pressed.update(cx, |it, _| it.held = Some(px(it.height) - event.position.y));
                }
            });
            let dragged = height.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                let Some(held) = dragged.read(cx).held else { return };
                if phase != DispatchPhase::Capture {
                    return;
                }
                let to = f32::from(event.position.y + held).max(lowest - BORDERS);
                dragged.update(cx, |it, _| it.height = to);
                field.update(cx, |field, cx| field.set_height(px(to), cx));
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    height.update(cx, |it, _| it.held = None);
                }
            });
        },
    );
    frame.child(corner.size(px(14.)).absolute().right_0().bottom_0())
}

struct Resized {
    height: f32,
    /// How much lower than the pointer its bottom is, while it's dragged.
    held: Option<Pixels>,
}

type Change = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A box to tick, and what's agreed to with it: a click anywhere on it does.
#[derive(IntoElement)]
pub struct Check {
    id: ElementId,
    is_on: bool,
    text: String,
    links: Vec<(Range<usize>, SharedString)>,
    size: f32,
    is_bold: bool,
    is_disabled: bool,
    focus: Option<FocusHandle>,
    change: Option<Change>,
}

impl Check {
    pub fn new(id: impl Into<ElementId>, is_on: bool) -> Self {
        Self {
            id: id.into(),
            is_on,
            text: format!("{OBJECT} "),
            links: Vec::new(),
            size: TEXT,
            is_bold: false,
            is_disabled: false,
            focus: None,
            change: None,
        }
    }

    pub fn words(mut self, words: &str) -> Self {
        self.text.push_str(words);
        self
    }

    /// Words of which some are a link: `address` says where a tag's goes.
    pub fn pieces(
        mut self,
        pieces: &[Piece],
        address: impl Fn(&str) -> Option<SharedString>,
    ) -> Self {
        for piece in pieces {
            let start = self.text.len();
            self.text.push_str(&piece.text);
            if let Some(address) = piece.tag.and_then(&address) {
                self.links.push((start..self.text.len(), address));
            }
        }
        self
    }

    pub fn text_size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn bold(mut self) -> Self {
        self.is_bold = true;
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    /// One of the caller's, to give it the keyboard.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    pub fn on_change(mut self, change: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// The browser's own, by whether the theme is a light one: a line, and what's in it.
fn unticked(cx: &App) -> (u32, u32) {
    let is_light = matches!(cx.theme(), Theme::Light | Theme::Slack);
    if is_light { (0x76_7676, 0xff_ffff) } else { (0x85_8585, 0x3b_3b3b) }
}

/// Chrome's dot, for one of some of which only one can be chosen.
/// `side`: 13 across as it comes. `focus`: if the keyboard's at it, when it's at them.
pub(crate) fn dot(
    is_on: bool,
    side: f32,
    focus: Option<&FocusHandle>,
    window: &Window,
    cx: &App,
) -> Div {
    let colours = cx.colours();
    let round = |side: f32| {
        div().flex().flex_none().items_center().justify_center().size(px(side)).rounded_full()
    };
    let border = if is_on { 0. } else { 1. };
    let it = round(side).relative();
    let it = it.children(focus.and_then(|focus| ring(focus, side / 2., border, window, cx)));
    if !is_on {
        let (line, inside) = unticked(cx);
        return it.border_1().border_color(gpui::rgb(line)).bg(gpui::rgb(inside));
    }
    let accent = colour(colours.accent);
    let inside = round(side - 2.).bg(colour(colours.on_accent)).child(round(side - 5.).bg(accent));
    it.bg(accent).child(inside)
}

/// Chrome's box, `side` across, without the room it has around it (Bootstrap takes that away).
pub(crate) fn tick(
    is_on: bool,
    side: f32,
    focus: &FocusHandle,
    window: &Window,
    cx: &App,
) -> AnyElement {
    const RADIUS: f32 = 2.;
    let colours = cx.colours();
    let (line, inside) = unticked(cx);
    let front = colour(colours.on_accent);
    let mark = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let at = |x: f32, y: f32| bounds.origin + point(px(side * x), px(side * y));
            let mut mark = PathBuilder::stroke(px(side * 0.16));
            mark.move_to(at(0.2, 0.5));
            mark.line_to(at(0.4, 0.7));
            mark.line_to(at(0.8, 0.2));
            if let Ok(mark) = mark.build() {
                window.paint_path(mark, front);
            }
        },
    );
    let it = div().relative().size(px(side)).rounded(px(RADIUS));
    let it = if is_on {
        it.bg(colour(colours.accent)).child(mark.size_full())
    } else {
        it.border_1().border_color(gpui::rgb(line)).bg(gpui::rgb(inside))
    };
    let border = if is_on { 0. } else { 1. };
    it.children(ring(focus, RADIUS, border, window, cx)).into_any_element()
}

/// Only to the web: a server says where some links go.
pub fn open_link(address: &str, cx: &App) {
    if address.starts_with("https://") || address.starts_with("http://") {
        cx.open_url(address);
    }
}

impl RenderOnce for Check {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = self.focus.unwrap_or_else(|| own_focus(self.id.clone(), window, cx));
        let focus = focus.tab_stop(!self.is_disabled);
        let mut plain = Look::plain(px(self.size), colour(cx.colours().fg));
        if self.is_bold {
            plain.weight = FontWeight::SEMIBOLD;
        }
        let mut looks = Vec::new();
        for (range, _) in &self.links {
            let linked = Look { colour: colour(cx.colours().link), underline: true, ..plain };
            looks.extend([(range.start, plain), (range.end, linked)]);
        }
        looks.push((self.text.len(), plain));
        let label: SharedString = self.text[OBJECT.len_utf8() + 1..].to_owned().into();
        let paragraph =
            Paragraph::new(self.text.into(), plain, looks, Vec::new(), px(self.size * 1.5));
        let paragraph = Rc::new(paragraph);
        let tick = tick(self.is_on, 13., &focus, window, cx);
        let tick = Object { element: tick, below: px(0.), middle: None };
        let words = RichText::new(paragraph.clone(), vec![tick]);

        let id = self.id.clone();
        let links = Links { paragraph, links: self.links.into() };
        let handles: Vec<_> = (0..links.links.len())
            .map(|index| own_focus(link_id(&id, index), window, cx).tab_stop(true))
            .collect();
        let stops = links.links.iter().zip(&handles).enumerate().map(|(index, (link, focus))| {
            let address = link.1.clone();
            div()
                .id(link_id(&id, index))
                .absolute()
                .size_0()
                .role(Role::Link)
                .aria_label(label_of(&label, &link.0))
                .track_focus(focus)
                .on_click(move |_, _, cx| open_link(&address, cx))
        });
        let stops: Vec<_> = stops.collect();
        let over = links.clone().over(handles, window, cx, &id);
        let (is_on, change) = (self.is_on, self.change.filter(|_| !self.is_disabled));
        div()
            .id(self.id)
            .role(Role::CheckBox)
            .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
            .aria_label(label)
            .track_focus(&focus)
            .relative()
            .when(self.is_disabled, |it| it.opacity(0.65))
            .child(words)
            .child(over)
            .on_click(move |click, window, cx| {
                // The keyboard's click is on the box.
                let link = links.under(click.position()).filter(|_| !click.is_keyboard());
                match (link, &change) {
                    (Some(address), _) => open_link(&address, cx),
                    (None, Some(change)) => change(!is_on, window, cx),
                    _ => {}
                }
            })
            .children(stops)
    }
}

fn link_id(id: &ElementId, index: usize) -> ElementId {
    ElementId::NamedChild(std::sync::Arc::new(id.clone()), format!("link-{index}").into())
}

/// The link's own words, of a label that's the text without its box.
fn label_of(label: &SharedString, link: &Range<usize>) -> SharedString {
    let before = OBJECT.len_utf8() + 1;
    label[link.start - before..link.end - before].to_owned().into()
}

#[derive(Clone)]
struct Links {
    paragraph: Rc<Paragraph>,
    links: Rc<[(Range<usize>, SharedString)]>,
}

impl Links {
    fn under(&self, at: gpui::Point<Pixels>) -> Option<SharedString> {
        let inside = self.paragraph.bounds()?.contains(&at);
        let at = inside.then(|| self.paragraph.character_under(at))??;
        self.links.iter().find(|(range, _)| range.contains(&at)).map(|(_, address)| address.clone())
    }

    /// The hand over a link, and the ring round the one the keyboard's at.
    fn over(
        self,
        handles: Vec<FocusHandle>,
        window: &mut Window,
        cx: &mut App,
        id: &ElementId,
    ) -> impl IntoElement + use<> {
        let is_over = window.use_keyed_state(link_id(id, usize::MAX), cx, |_, _| false);
        let shade = colour(cx.colours().accent_text);
        let paint =
            move |_: Bounds<Pixels>, hitbox: gpui::Hitbox, window: &mut Window, cx: &mut App| {
                let is_link = self.under(window.mouse_position()).is_some();
                if is_link {
                    window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                }
                if window.last_input_was_keyboard() {
                    let focused = handles.iter().position(|focus| focus.is_focused(window));
                    if let Some(index) = focused {
                        self.ring(index, shade, window);
                    }
                }
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    let now = self.under(event.position).is_some();
                    if phase == DispatchPhase::Capture && now != *is_over.read(cx) {
                        is_over.update(cx, |it, cx| {
                            *it = now;
                            cx.notify();
                        });
                    }
                });
                let _ = cx;
            };
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            paint,
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn ring(&self, index: usize, shade: Hsla, window: &mut Window) {
        let link = &self.links[index].0;
        for row in self.paragraph.row_places() {
            let (from, to) = (link.start.max(row.range.start), link.end.min(row.range.end));
            let ends = self.paragraph.x_in_row(&row, from).zip(self.paragraph.x_in_row(&row, to));
            let Some((left, right)) = ends.filter(|_| from < to) else { continue };
            let mut round = row.bounds;
            round.origin.x = left - px(4.);
            round.size.width = right - left + px(8.);
            let line = gpui::outline(round, shade, gpui::BorderStyle::Solid);
            window.paint_quad(line.corner_radii(px(4.)).border_widths(px(2.)));
        }
    }
}
