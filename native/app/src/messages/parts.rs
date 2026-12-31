//! What can be pressed and chosen under a bot's message (`MessageComponents.jsx`), and that it has yet to answer. The bot's
//! asked; what it says comes as messages do.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Context, Div, EventEmitter, FocusHandle,
    FontWeight, Hsla, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Render, Role,
    ScrollHandle, SharedString, Stateful, Svg, Task, Transformation, Window, anchored, deferred,
    div, percentage, prelude::*, px, relative,
};
use voicaw_client::bots::{Button, Choice, Does, Part, Select, Sign, Style};
use voicaw_client::chat::Message;
use voicaw_client::theme::{Colour, TEXT_SM};

use super::reactions::picture;
use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{self, Size, own_focus, ring};
use crate::clock::now;
use crate::form::open_link;
use crate::known::{Author, Known};
use crate::look::Looks;
use crate::message_text::{Pressed, Target};
use crate::named::Named;
use crate::scroll::{Bar, scrolls, show_row};
use crate::ui::{TEXT, colour, falls, icon, placed, text, tip, under_pointer};

/// How long it's said that a bot didn't answer.
const SAYS: Duration = Duration::from_secs(5);
/// How long a bot has to answer, in seconds: the server takes nothing later.
const ANSWERS_WITHIN: i64 = 15 * 60;
const RADIUS: f32 = 4.;
/// Of a select, and of the list under it.
const WIDTH: f32 = 400.;
const HIGHEST: f32 = 300.;
/// In a list under a message, as large as what's written.
const LISTED: f32 = 15.;
/// An emoji beside words of 1 px.
const EMOJI: f32 = 1.375;
/// Of a person's picture or a sign before what can be chosen.
const FACE: Pixels = px(22.);

/// A list that's open.
struct Open {
    of: Arc<str>,
    choices: Vec<Choice>,
    /// The one the keyboard's at.
    at: Option<usize>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    done: FocusHandle,
}

pub struct Parts {
    message: Arc<Message>,
    known: Rc<dyn Known>,
    open: Option<Open>,
    /// What's been chosen where several can be, until it's sent.
    chosen: HashMap<Arc<str>, Vec<String>>,
    /// What the bot's been asked with.
    busy: Option<Arc<str>>,
    trouble: Option<(SharedString, Task<()>)>,
}

impl EventEmitter<Pressed> for Parts {}

impl Parts {
    pub fn new(message: Arc<Message>, known: Rc<dyn Known>) -> Self {
        Self { message, known, open: None, chosen: HashMap::new(), busy: None, trouble: None }
    }

    /// Whether there's anything of a message to show.
    pub fn are_in(message: &Message) -> bool {
        message.is_thinking() || message.plain.as_ref().is_some_and(|it| !it.parts.is_empty())
    }

    pub fn set(&mut self, message: Arc<Message>, cx: &mut Context<Self>) {
        self.message = message;
        // It may not be there any more, or may offer something else.
        if self.open.as_ref().is_some_and(|open| self.select(&open.of).is_none()) {
            self.open = None;
        }
        cx.notify();
    }

    /// Somebody's in the middle of something here.
    pub fn is_used(&self) -> bool {
        self.open.is_some() || self.busy.is_some() || !self.chosen.is_empty()
    }

    fn rows(&self) -> &[Vec<Part>] {
        self.message.plain.as_ref().map_or(&[], |plain| &plain.parts)
    }

    fn select(&self, id: &str) -> Option<&Select> {
        self.rows().iter().flatten().find_map(|part| match part {
            Part::Select(select) if *select.id == *id => Some(select),
            _ => None,
        })
    }

    /// The bot answered, or it's said why it didn't.
    pub fn done(&mut self, done: &Result<(), SharedString>, cx: &mut Context<Self>) {
        self.busy = None;
        self.trouble = done.as_ref().err().map(|why| {
            let timer = cx.background_executor().timer(SAYS);
            let goes = cx.spawn(async move |this, cx| {
                timer.await;
                let _ = this.update(cx, |this, cx| {
                    this.trouble = None;
                    cx.notify();
                });
            });
            (why.clone(), goes)
        });
        cx.notify();
    }

    fn ask(&mut self, id: &Arc<str>, values: Option<Vec<String>>, cx: &mut Context<Self>) {
        if self.busy.is_none() {
            (self.busy, self.trouble) = (Some(id.clone()), None);
            cx.emit(Pressed(Target::Ask(id.clone(), values)));
            cx.notify();
        }
    }

    fn close(&mut self, field: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.open.take()
            && (open.focus.is_focused(window) || open.done.is_focused(window))
        {
            window.focus(field, cx);
        }
        cx.notify();
    }

    fn open(
        &mut self,
        id: &Arc<str>,
        field: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was = self.open.as_ref().map(|open| open.of.clone());
        self.close(field, window, cx);
        if was.as_ref() == Some(id) {
            return;
        }
        let Some(select) = self.select(id) else { return };
        let choices = self.known.choices(&select.from);
        let (focus, done) = (cx.focus_handle(), cx.focus_handle());
        window.focus(&focus, cx);
        let (of, scroll) = (id.clone(), ScrollHandle::new());
        self.open = Some(Open { of, choices, at: None, scroll, focus, done });
    }

    fn chosen(&self, select: &Select) -> Vec<String> {
        self.chosen.get(&select.id).unwrap_or(&select.first).clone()
    }

    /// Several are ticked first; one's sent at once.
    fn choose(
        &mut self,
        value: &str,
        field: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(select) = self.open.as_ref().and_then(|open| self.select(&open.of)) else {
            return;
        };
        if select.is_multiple() {
            let chosen = select.pressed(&self.chosen(select), value);
            self.chosen.insert(select.id.clone(), chosen);
            return cx.notify();
        }
        let id = select.id.clone();
        self.close(field, window, cx);
        self.ask(&id, Some(vec![value.to_owned()]), cx);
    }

    fn send(&mut self, field: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        let Some(select) = self.open.as_ref().and_then(|open| self.select(&open.of)) else {
            return;
        };
        let (id, chosen) = (select.id.clone(), self.chosen(select));
        if select.takes(chosen.len()) {
            self.close(field, window, cx);
            // It's as it was before anybody chose, unless the bot changes it.
            self.chosen.remove(&id);
            self.ask(&id, Some(chosen), cx);
        }
    }

    fn key(
        &mut self,
        event: &KeyDownEvent,
        field: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_multiple =
            self.open.as_ref().and_then(|it| self.select(&it.of)?.is_multiple().into());
        let Some(open) = &mut self.open else { return };
        let last = open.choices.len().saturating_sub(1);
        let is_done = open.done.is_focused(window);
        match event.keystroke.key.as_str() {
            "escape" => self.close(field, window, cx),
            "tab" if is_multiple == Some(true) => {
                window.focus(if is_done { &open.focus } else { &open.done }, cx);
            }
            "tab" => self.close(field, window, cx),
            _ if is_done => return,
            "enter" | "space" => {
                let value = open.at.and_then(|at| Some(open.choices.get(at)?.value.clone()));
                if let Some(value) = value {
                    self.choose(&value, field, window, cx);
                }
            }
            key => {
                let at = match (key, open.at) {
                    ("down", at) => at.map_or(0, |at| (at + 1).min(last)),
                    ("up", at) => at.map_or(last, |at| at.saturating_sub(1)),
                    ("home", _) => 0,
                    ("end", _) => last,
                    _ => return,
                };
                open.at = Some(at);
                show_row(&open.scroll, at);
                cx.notify();
            }
        }
        cx.stop_propagation();
    }

    fn button(
        &self,
        id: SharedString,
        of: &Button,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colours = cx.colours();
        let raised = (colours.bg_elevated, colours.bg_elevated_hover);
        let ((behind, under), front) = match &of.does {
            Does::Open(_) | Does::Ask(_, Style::Secondary) => (raised, colours.fg),
            Does::Ask(_, style) => {
                let behind = match style {
                    Style::Success => (colours.success, colours.success_hover),
                    Style::Danger => (colours.danger, colours.danger_hover),
                    _ => (colours.accent, colours.accent_hover),
                };
                (behind, colours.on_accent)
            }
        };
        let has_line = front == colours.fg;
        let is_link = matches!(of.does, Does::Open(_));
        let is_busy = matches!(&of.does, Does::Ask(id, _) if self.busy.as_ref() == Some(id));
        let is_disabled = of.is_disabled || !is_link && self.busy.is_some();
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(!is_disabled);
        let front = colour(front);
        let sign = match (&of.emoji, is_busy) {
            (_, true) => Some(spins(px(14.), front)),
            (Some(emoji), _) => {
                let drawn = picture(emoji, px(14. * EMOJI), &*self.known);
                Some(drawn.mx(px(0.7)).into_any_element())
            }
            _ => None,
        };
        let label = of.label.clone().map(|label| div().min_w_0().truncate().child(text(label)));
        let name = of.label.clone().or_else(|| of.emoji.as_deref().map(str::to_owned));
        let name = SharedString::from(name.unwrap_or_default());
        let leads = is_link.then(|| {
            let sign = icon(icon::ARROW_UP_RIGHT_FROM_SQUARE).size(px(11.));
            div().w(px(13.75)).flex().justify_center().child(sign.text_color(front.opacity(0.8)))
        });
        let does = of.does.clone();
        let hint = match &does {
            Does::Open(url) if !is_disabled => {
                Some(cx.t_with("components.linkTitle", &[("url", url)]))
            }
            _ => None,
        };
        div()
            .id(id)
            .named_as(|| format!("part {name}"))
            .role(if is_link { Role::Link } else { Role::Button })
            .aria_label(name.clone())
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_h(px(32.))
            .max_w_full()
            .py(px(2.))
            .px(px(14.))
            .when(has_line, |it| {
                it.py(px(1.)).px(px(13.)).border_1().border_color(colour(colours.border_light))
            })
            .rounded(px(RADIUS))
            .bg(colour(behind))
            .text_color(front)
            .text_size(px(14.))
            .line_height(px(16.8))
            .font_weight(FontWeight::MEDIUM)
            .when(is_disabled, |it| it.opacity(if is_busy { 0.8 } else { 0.5 }))
            .when_some(hint, |it, hint| it.tooltip(tip(hint)))
            .when(!is_disabled, |it| {
                it.cursor_pointer()
                    .child(under_pointer())
                    .hover(|it| it.bg(colour(under)))
                    .on_click(cx.listener(move |this, _, _, cx| match &does {
                        Does::Ask(id, _) => this.ask(id, None, cx),
                        Does::Open(url) => open_link(url, cx),
                    }))
            })
            .children(sign)
            .children(label)
            .children(leads)
            .children(ring(&focus, RADIUS, 1., window, cx))
            .into_any_element()
    }

    /// What's chosen, or what it's for.
    fn field(&self, of: &Select, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let chosen = self.chosen(of);
        let hint = match &of.placeholder {
            Some(words) => words.clone().into(),
            None => cx.t("components.selectPlaceholder"),
        };
        let says = match &chosen[..] {
            [] => hint.clone(),
            [one] => {
                let all = self.known.choices(&of.from);
                let label = all.into_iter().find(|it| it.value == *one).map(|it| it.label);
                label.unwrap_or_else(|| one.clone()).into()
            }
            all => cx.t_count("components.selectCount", all.len() as u64, &[]),
        };
        let front = if chosen.is_empty() { colours.placeholder } else { colours.fg };
        let front = colour(front);
        let id = SharedString::from(format!("select {}", of.id));
        let is_disabled = of.is_disabled || self.busy.is_some();
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(!is_disabled);
        let place = window
            .use_keyed_state(SharedString::from(format!("{id} place")), cx, |_, _| {
                Rc::new(Cell::<Bounds<Pixels>>::default())
            })
            .read(cx)
            .clone();
        let open = self.open.as_ref().filter(|open| open.of == of.id);
        let list = open.map(|open| self.list(of, open, &hint, (&place, &focus), window, cx));
        let sign = match self.busy.as_ref() == Some(&of.id) {
            true => spins(px(14.), front),
            false => icon(icon::CHEVRON_DOWN).size(px(14.)).text_color(front).into_any_element(),
        };
        let (opens, by_key) = ((of.id.clone(), focus.clone()), (of.id.clone(), focus.clone()));
        let field = div()
            .id(id)
            .named_as(|| format!("select {}", of.id))
            .role(Role::ComboBox)
            .aria_label(format!("{hint}: {says}"))
            .aria_expanded(open.is_some())
            .track_focus(&focus)
            .relative()
            .w_full()
            .min_h(px(40.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .py(px(6.))
            .px(px(12.))
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(RADIUS))
            .bg(colour(colours.bg_base))
            .text_color(front)
            .text_size(px(14.))
            .line_height(px(21.))
            .when(is_disabled, |it| it.opacity(0.5))
            .when(!is_disabled, |it| {
                it.cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open(&opens.0, &opens.1, window, cx);
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "up" | "down") {
                            cx.stop_propagation();
                            this.open(&by_key.0, &by_key.1, window, cx);
                        }
                    }))
            })
            .child(placed(&place))
            .child(div().min_w_0().truncate().child(text(says)))
            .child(sign)
            .children(ring(&focus, RADIUS, 1., window, cx));
        div().relative().w_full().max_w(px(WIDTH)).child(field).children(list).into_any_element()
    }

    fn list(
        &self,
        of: &Select,
        open: &Open,
        label: &SharedString,
        (place, field): (&Rc<Cell<Bounds<Pixels>>>, &FocusHandle),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colours = cx.colours();
        let chosen = self.chosen(of);
        let empty = open.choices.is_empty().then(|| {
            let muted = colour(colours.fg_muted);
            div().p(px(8.)).text_color(muted).child(text(cx.t("components.noChoices")))
        });
        let rows = open.choices.iter().enumerate().map(|(at, choice)| {
            let is_chosen = chosen.contains(&choice.value);
            let (value, field) = (choice.value.clone(), field.clone());
            let check = is_chosen.then(|| {
                icon(icon::CHECK).size(px(LISTED)).text_color(colour(colours.accent_text))
            });
            offered(choice, is_chosen || open.at == Some(at), None, &*self.known, cx)
                .id(("choice", at))
                .role(Role::ListBoxOption)
                .aria_label(choice.label.clone())
                .aria_selected(is_chosen)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.choose(&value, &field, window, cx);
                }))
                .children(check)
                .named_as(|| format!("choice {}", choice.label))
        });
        let rows = div()
            .id("choices")
            .role(Role::ListBox)
            .aria_label(label.clone())
            .p(px(4.))
            .children(rows.collect::<Vec<_>>())
            .children(empty);
        let rows = scrolls("parts-choices", &open.scroll, Bar::Page, rows, window, cx);
        let done = of.is_multiple().then(|| {
            let field = field.clone();
            let done = button::Button::new("choices-done", cx.t("components.selectDone"))
                .size(Size::Small)
                .called("choices-done")
                .focus(&open.done)
                .disabled(!of.takes(chosen.len()))
                .on_press(cx.listener(move |this, _, window, cx| this.send(&field, window, cx)));
            div()
                .flex_none()
                .flex()
                .justify_end()
                .p(px(6.))
                .border_t_1()
                .border_color(colour(colours.border_dark))
                .child(done)
        });
        let (outside, by_key) = (field.clone(), field.clone());
        let at_field = place.clone();
        let list = div()
            .track_focus(&open.focus)
            .occlude()
            .w(place.get().size.width + px(2.))
            .max_h(px(HIGHEST))
            .flex()
            .flex_col()
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS))
            .bg(colour(colours.popup))
            .shadow(vec![falls(colours.popup_shadow, 8., 16.)])
            .text_color(colour(colours.fg))
            .text_size(px(LISTED))
            .line_height(relative(1.6))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                this.key(event, &by_key, window, cx);
            }))
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                // That closes it by itself.
                if !at_field.get().contains(&event.position) {
                    this.close(&outside, window, cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(rows)
            .children(done)
            .named("choices");
        let under = anchored().snap_to_window_with_margin(px(8.)).child(list);
        div().absolute().left_0().top(relative(1.)).mt(px(4.)).child(deferred(under))
    }

    /// "Helper is thinking…", its dots one after the other for as long as it may still answer.
    fn thinking(&self, cx: &App) -> Stateful<Div> {
        let name = Author::of(&self.message, &*self.known).name.unwrap_or_default();
        let says = cx.t_with("components.thinking", &[("name", &name)]);
        let is_late = now() / 1000 - self.message.at > ANSWERS_WITHIN;
        let dot = |at: u8| {
            if is_late {
                return div().child(".").into_any_element();
            }
            let turns = Animation::new(Duration::from_millis(1200)).repeat();
            div()
                .child(".")
                .with_animation(("dot", u32::from(at)), turns, move |it, time| {
                    it.opacity(brightness(time - f32::from(at) / 6.))
                })
                .into_any_element()
        };
        div()
            .id("thinking")
            .role(Role::Status)
            .aria_label(says.clone())
            .flex()
            .italic()
            .text_color(colour(cx.colours().fg_muted))
            .child(text(says))
            .children([0, 1, 2].map(dot))
            .named("thinking")
    }
}

/// Of a dot, `at` in its time: it lights up in the middle of the first four fifths.
fn brightness(at: f32) -> f32 {
    let from_middle = (at.rem_euclid(1.) - 0.4).abs() / 0.4;
    // As a browser's `ease` does, near enough for a dot.
    let lit = crate::ui::ease([0.25, 0.1, 0.25, 1.], (1. - from_middle).clamp(0., 1.));
    0.2 + 0.8 * lit
}

/// Something's being waited for.
pub(crate) fn spins(side: Pixels, shade: Hsla) -> AnyElement {
    let turns = Animation::new(Duration::from_secs(2)).repeat();
    let turned = |it: Svg, at| it.with_transformation(Transformation::rotate(percentage(at)));
    let sign = icon(icon::SPINNER).size(side).text_color(shade);
    sign.with_animation("spins", turns, turned).into_any_element()
}

/// One of what can be chosen, `is_lit` as under the pointer. `before`: what's in front of it.
pub(crate) fn offered(
    choice: &Choice,
    is_lit: bool,
    before: Option<AnyElement>,
    known: &dyn Known,
    cx: &App,
) -> Div {
    // Lines are a little higher under a message than in a form.
    let (size, line, emoji_side) =
        if before.is_none() { (LISTED, 1.6, px(LISTED * EMOJI)) } else { (TEXT, 1.5, px(18.)) };
    let colours = cx.colours();
    let under = colour(colours.bg_hover);
    let sign = |path, shade: Option<Colour>| {
        let sign = icon(path).size(px(size)).text_color(colour(shade.unwrap_or(colours.fg_muted)));
        div().flex_none().w(FACE).flex().justify_center().child(sign).into_any_element()
    };
    let sign = match &choice.sign {
        Sign::None => None,
        Sign::Emoji(emoji) => {
            Some(picture(emoji, emoji_side, known).flex_none().into_any_element())
        }
        Sign::Person(id) => {
            let person = id.to_string();
            let name = known.username(&person).unwrap_or_else(|| choice.label.clone());
            let face = avatar(*id, name, known.picture(&person), FACE);
            Some(div().flex_none().child(face).into_any_element())
        }
        Sign::Role(shade) => Some(sign(icon::AT, *shade)),
        Sign::Channel { is_voice: true } => Some(sign(icon::VOLUME_HIGH, None)),
        Sign::Channel { is_voice: false } => Some(sign(icon::HASHTAG, None)),
    };
    let description = choice.description.clone().map(|words| {
        let muted = colour(colours.fg_muted);
        div().text_size(px(TEXT_SM)).text_color(muted).child(text(words))
    });
    let words = div()
        .flex_1()
        .min_w_0()
        .child(div().truncate().child(text(choice.label.clone())))
        .children(description);
    div()
        .relative()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .p(px(8.))
        .rounded(px(RADIUS))
        .text_size(px(size))
        .line_height(relative(line))
        .cursor_pointer()
        .when(is_lit, |it| it.bg(under))
        .hover(move |it| it.bg(under))
        .children(before)
        .children(sign)
        .child(words)
}

impl Render for Parts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.message.is_thinking() {
            return div().child(self.thinking(cx));
        }
        let rows = self.rows().iter().enumerate().map(|(row, parts)| {
            let parts = parts.iter().enumerate().map(|(at, part)| match part {
                Part::Button(button) => {
                    self.button(format!("part-{row}-{at}").into(), button, window, cx)
                }
                Part::Select(select) => self.field(select, window, cx),
            });
            let parts: Vec<_> = parts.collect();
            div().flex().flex_wrap().gap(px(8.)).children(parts)
        });
        let rows: Vec<_> = rows.collect();
        let trouble = self.trouble.as_ref().map(|(why, _)| {
            div()
                .id("part-trouble")
                .role(Role::Alert)
                .aria_label(why.clone())
                .text_size(px(13.))
                .line_height(px(19.5))
                .text_color(colour(cx.colours().danger_text))
                .child(text(why.clone()))
                .named("part-trouble")
        });
        div().flex().flex_col().gap(px(6.)).pt(px(6.)).children(rows).children(trouble)
    }
}
