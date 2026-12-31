//! A message with whose it is and when it was sent (`MessageRow` in `MessageList.jsx`): with a picture, or in a compact
//! chat on one line.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyView, App, ClickEvent, Context, DispatchPhase, Div, Entity,
    EventEmitter, HitboxBehavior, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Render,
    Role, SharedString, Stateful, Task, Window, canvas, div, prelude::*, px,
};
use voicaw_client::chat::{Above, Body, Display, Forward, Id, Message, Plain, Poll, Row, Used};
use voicaw_client::dates::Moment;
use voicaw_client::formatted::mentioned;

use super::day::{LINE_ABOVE, LINE_BELOW, day_line, new_line};
use super::notice::{lines, notice};
use super::parts::Parts;
use super::poll::{Closed, PollCard};
use super::reactions::Card;
use super::snippet::{answered, command, snippet, whose_command};
use super::tools::{Allowed, has_versions};
use crate::assets::icon;
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::card::Place;
use crate::known::{Author, Known, hides};
use crate::look::Looks;
use crate::message_text::{Act, Around, Doubt, Marks, MessageText, Name, Pressed, Spot, Target};
use crate::named::Named;
use crate::selecting::Selection;
use crate::threads::summary;
use crate::ui::{colour, icon, placed, text, tip};

const PICTURE: Pixels = px(44.);
/// What the text is moved over for the picture, or for the time.
const GUTTER: f32 = 56.;
const COMPACT_GUTTER: f32 = 72.;
const SMALL: Pixels = px(11.);
/// How high its buttons are, over it.
const TOOLS: Pixels = px(36.);
const LIT: Duration = Duration::from_secs(2);

/// What goes on around the messages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Beside {
    /// The one that's being answered.
    pub answered: Option<i64>,
    /// The one whose menu is open.
    pub menu: Option<Id>,
    /// The one that an emoji's picked for.
    pub reacting: Option<Id>,
    /// Something can be done with them.
    pub can_write: bool,
    /// Nothing at all: only what this device kept is shown.
    pub is_kept: bool,
    /// Nothing new can be written in the chat.
    pub is_closed: bool,
}

/// Where the pointer is, and since then where its buttons are.
#[derive(Default)]
struct Pointed {
    is_here: bool,
    is_on_tools: bool,
    are_inside: bool,
}

pub struct MessageRow {
    row: Row,
    known: Rc<dyn Known>,
    text: Entity<MessageText>,
    /// Under its text, if it's a poll.
    poll: Option<Entity<PollCard>>,
    /// Under it, if it's a bot's with something to press.
    parts: Option<Entity<Parts>>,
    /// It names them.
    is_for_me: bool,
    /// It's being answered.
    is_answered: bool,
    has_menu: bool,
    /// Another one has: the pointer does nothing to this one.
    is_quiet: bool,
    is_beside_edit: bool,
    can_write: bool,
    is_kept: bool,
    is_closed: bool,
    /// Whoever wrote it is blocked, but it's wanted.
    is_unhidden: bool,
    is_edited_now: bool,
    pointed: Pointed,
    pub(super) card: Card,
    /// Somebody's just been brought to it: which time that was, and since when.
    lit: Option<(usize, Task<()>)>,
    /// As which of what's selected.
    selecting: Option<(Entity<Selection>, u64)>,
}

impl EventEmitter<Pressed> for MessageRow {}

impl MessageRow {
    pub fn new(row: Row, known: Rc<dyn Known>, cx: &mut Context<Self>) -> Self {
        let poll = polled(&row.message, None, &known, cx);
        let text = said(&row.message, poll.as_ref(), &known, cx);
        show_previews(&text, &row.message, &*known, cx);
        let is_for_me = is_for_me(&row.message, &*known);
        let mut this = Self {
            row,
            known,
            text,
            poll,
            parts: None,
            is_for_me,
            is_answered: false,
            has_menu: false,
            is_quiet: false,
            is_beside_edit: false,
            can_write: false,
            is_kept: false,
            is_closed: false,
            is_unhidden: false,
            is_edited_now: false,
            pointed: Pointed::default(),
            card: Card::default(),
            lit: None,
            selecting: None,
        };
        this.show_parts(cx);
        this.permit(cx);
        this
    }

    /// One that's shown outside its chat, with only what it says and whose it is.
    pub fn alone(message: &Message, known: Rc<dyn Known>, cx: &mut Context<Self>) -> Self {
        let mut message = message.clone();
        (message.parent, message.pin, message.is_edited) = (None, None, false);
        message.reactions.clear();
        if let Some(plain) = message.plain.as_mut().map(Arc::make_mut) {
            (plain.thread, plain.used) = (None, None);
        }
        let row = Row {
            message: Arc::new(message),
            is_misplaced: false,
            goes_on: false,
            is_followed: false,
            starts_day: false,
            starts_new: false,
            above: Above::Message,
        };
        Self { is_for_me: false, ..Self::new(row, known, cx) }
    }

    pub fn message(&self) -> &Arc<Message> {
        &self.row.message
    }

    fn show_parts(&mut self, cx: &mut Context<Self>) {
        let message = &self.row.message;
        if !Parts::are_in(message) {
            self.parts = None;
        } else if let Some(parts) = &self.parts {
            parts.update(cx, |parts, cx| parts.set(message.clone(), cx));
        } else {
            let parts = cx.new(|_| Parts::new(message.clone(), self.known.clone()));
            cx.subscribe(&parts, |_, _, Pressed(target), cx| cx.emit(Pressed(target.clone())))
                .detach();
            self.parts = Some(parts);
        }
        let parts = self.parts.clone().map(Into::into);
        self.text.update(cx, |text, cx| text.set_parts(parts, cx));
    }

    pub fn bot_answered(&self, done: &Result<(), SharedString>, cx: &mut Context<Self>) {
        if let Some(parts) = &self.parts {
            parts.update(cx, |parts, cx| parts.done(done, cx));
        }
    }

    /// What's under it for its links can be taken away or not.
    fn permit(&self, cx: &mut Context<Self>) {
        let is = Allowed::of(&self.row.message, self.can_write, &*self.known).remove_previews;
        self.text.update(cx, |text, cx| text.set_removable(is, cx));
    }

    /// Somebody's called something else, or looks different.
    pub fn faces_changed(&mut self, cx: &mut Context<Self>) {
        self.permit(cx);
        self.text.update(cx, MessageText::changed);
        if let Some(poll) = &self.poll {
            poll.update(cx, |_, cx| cx.notify());
        }
        if let Some(parts) = &self.parts {
            parts.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    fn is_blocked(&self) -> bool {
        hides(&self.row.message, &*self.known)
    }

    fn unhide(&mut self, is_unhidden: bool, cx: &mut Context<Self>) {
        self.is_unhidden = is_unhidden;
        cx.notify();
    }

    /// Under or in the place of one that's hidden.
    fn unhides(&self, cx: &mut Context<Self>) -> Button {
        let (is_unhidden, says) = match self.is_unhidden {
            true => (false, "chat.blocked.hide"),
            false => (true, "chat.blocked.show"),
        };
        Button::new("unhide", cx.t(says))
            .kind(Kind::Underlined)
            .size(Size::Bare)
            .called("unhide")
            .on_press(cx.listener(move |this, _, _, cx| this.unhide(is_unhidden, cx)))
    }

    /// In the place of what somebody says who's blocked (`BlockedMessage.jsx`).
    fn hidden(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .py(px(4.))
            .pl(px(COMPACT_GUTTER))
            .pr(px(16.))
            .text_size(px(14.))
            .text_color(colour(cx.colours().fg_muted))
            .child(text(cx.t("chat.blocked.message")))
            .child(self.unhides(cx))
    }

    /// It can be selected, as `item` in what `selection` is of.
    pub fn selectable(&mut self, selection: &Entity<Selection>, item: u64, cx: &mut Context<Self>) {
        if self.selecting.as_ref().is_some_and(|(_, before)| *before == item) {
            return;
        }
        self.selecting = Some((selection.clone(), item));
        self.text.update(cx, |text, cx| text.selectable(selection, item, cx));
    }

    /// Adds what's copied of it, as `MessageText::copy` does. `is_first`: nothing above it is copied too.
    pub fn copy(
        &mut self,
        (from, to): (Spot, Option<Spot>),
        is_first: bool,
        into: &mut String,
        cx: &mut Context<Self>,
    ) {
        if self.is_blocked() && !self.is_unhidden {
            return;
        }
        // What's over it, if something above that is copied too.
        if self.row.starts_day && !is_first {
            into.push_str(&cx.dates().long_date(Moment::here(self.row.message.at * 1000)));
            into.push('\n');
        }
        let quotes = !is_first && !self.row.message.is_notice();
        if let Some(used) = self.used().filter(|_| quotes) {
            let words = whose_command(used, &*self.known, cx);
            into.extend(words.iter().map(|piece| &*piece.text));
            into.push('\n');
        }
        if let Some(parent) = self.row.message.parent.as_ref().filter(|_| quotes) {
            into.push_str(&answered(parent, &*self.known, cx).copied());
        }
        // It may not have been drawn yet.
        self.dress(cx);
        self.text.update(cx, |text, cx| text.copy(from, to, into, cx));
    }

    /// Shows which one somebody was brought to.
    pub fn light(&mut self, cx: &mut Context<Self>) {
        let timer = cx.background_executor().timer(LIT);
        let ends = cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |this, cx| {
                this.lit = None;
                cx.notify();
            });
        });
        self.lit = Some((self.lit.as_ref().map_or(0, |(times, _)| times + 1), ends));
        cx.notify();
    }

    pub fn set_beside(&mut self, beside: &Beside, cx: &mut Context<Self>) {
        let id = &self.row.message.id;
        let is_answered = beside.answered.is_some() && id.stored() == beside.answered;
        let busy = beside.reacting.as_ref().or(beside.menu.as_ref());
        let (has_menu, is_quiet) = (busy == Some(id), busy.is_some_and(|busy| busy != id));
        let now = (is_answered, has_menu, is_quiet, beside.can_write);
        (self.is_kept, self.is_closed) = (beside.is_kept, beside.is_closed);
        self.show_kept(cx);
        let before = (self.is_answered, self.has_menu, self.is_quiet, self.can_write);
        (self.is_answered, self.has_menu, self.is_quiet, self.can_write) = now;
        if before != now {
            self.permit(cx);
            cx.notify();
        }
    }

    fn show_kept(&self, cx: &mut Context<Self>) {
        if let Some(poll) = &self.poll {
            poll.update(cx, |poll, cx| poll.set_kept(self.is_kept, self.is_closed, cx));
        }
    }

    pub fn poll_done(&self, done: &Result<(), SharedString>, cx: &mut Context<Self>) {
        if let Some(poll) = &self.poll {
            poll.update(cx, |poll, cx| poll.done(done, cx));
        }
    }

    /// `editing`: the one that's being edited, and in what.
    pub fn set_editing(&mut self, editing: Option<&(i64, AnyView)>, cx: &mut Context<Self>) {
        let view = editing.filter(|(id, _)| self.row.message.id.stored() == Some(*id));
        let is_beside = editing.is_some() && view.is_none();
        if std::mem::replace(&mut self.is_beside_edit, is_beside) != is_beside {
            cx.notify();
        }
        if self.is_edited_now || view.is_some() {
            self.is_edited_now = view.is_some();
            let view = view.map(|(_, view)| view.clone());
            self.text.update(cx, |text, cx| text.set_instead(view, cx));
            cx.notify();
        }
    }

    pub(super) fn known(&self) -> &dyn Known {
        &*self.known
    }

    pub(super) fn allowed(&self) -> Allowed {
        let allowed = Allowed::of(&self.row.message, self.can_write, &*self.known);
        allowed.without_reply(self.is_closed)
    }

    pub(super) fn has_tools(&self) -> bool {
        self.can_write && self.is_pointed()
    }

    pub(super) fn are_tools_inside(&self) -> bool {
        self.pointed.are_inside
    }

    pub(super) fn over_tools(&mut self, is_over: bool, cx: &mut Context<Self>) {
        self.pointed.is_on_tools = is_over;
        cx.notify();
    }

    /// `room`: how much of the list is seen above it.
    fn pointed_at(&mut self, is_here: bool, room: Pixels, cx: &mut Context<Self>) {
        if self.pointed.is_here != is_here {
            // They stay where they came.
            if is_here && !self.has_tools() {
                self.pointed.are_inside = room < TOOLS;
            }
            self.pointed.is_here = is_here;
            cx.notify();
        }
    }

    /// Knows when the pointer's on it, whether that was moved there or it was scrolled there.
    fn watched(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let row = cx.entity();
        canvas(
            |bounds, window, _| {
                let room = bounds.top() - window.content_mask().bounds.top();
                (window.insert_hitbox(bounds, HitboxBehavior::Normal), room)
            },
            move |_, (area, room), window, cx| {
                let tell = move |row: &Entity<Self>, is_here, cx: &mut App| {
                    row.update(cx, |row, cx| row.pointed_at(is_here, room, cx));
                };
                let is_here = area.is_hovered(window);
                if row.read(cx).pointed.is_here != is_here {
                    let row = row.clone();
                    // Nothing asks to be drawn again while it's being drawn.
                    window.defer(cx, move |_, cx| tell(&row, is_here, cx));
                }
                window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        tell(&row, area.is_hovered(window), cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    /// A right click anywhere on it.
    fn wants_menu(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_private() {
            cx.emit(Pressed(Target::Do(Act::Menu(event.position))));
        }
    }

    /// Something hidden in it was opened.
    pub fn is_opened(&self, cx: &App) -> bool {
        self.is_edited_now
            || self.text.read(cx).is_opened(cx)
            || self.poll.as_ref().is_some_and(|it| it.read(cx).is_used(cx))
            || self.parts.as_ref().is_some_and(|it| it.read(cx).is_used())
    }

    /// It isn't drawn any more: it was scrolled away.
    pub fn out_of_sight(&self, cx: &mut App) {
        MessageText::out_of_sight(&self.text, cx);
    }

    /// Where its text ends.
    pub fn end(&mut self, cx: &mut Context<Self>) -> Spot {
        self.dress(cx);
        self.text.update(cx, |text, cx| text.end(cx))
    }

    fn dress(&self, cx: &mut Context<Self>) {
        if self.row.message.is_notice() {
            return;
        }
        let around = self.around(cx.settings().messages == Display::Compact, cx);
        let is_failed = matches!(self.row.message.id, Id::Unsent(_));
        self.text.update(cx, |text, cx| {
            text.set_around(around, cx);
            text.set_failed(is_failed, cx);
        });
    }

    /// The same message, changed or standing elsewhere. Says whether it has another text, which can't be the one that
    /// was selected any more.
    pub fn set(&mut self, row: Row, cx: &mut Context<Self>) -> bool {
        let is_other =
            self.row.message.body != row.message.body || self.row.message.by != row.message.by;
        let has_others = self.row.message.embeds != row.message.embeds
            || self.row.message.plain != row.message.plain;
        self.row = row;
        // It may just have been stored.
        self.text.read(cx).set_message(self.row.message.id.stored());
        let before = self.poll.take();
        self.poll = polled(&self.row.message, before, &self.known, cx);
        self.show_kept(cx);
        if is_other {
            self.text = said(&self.row.message, self.poll.as_ref(), &self.known, cx);
            self.is_edited_now = false;
            if let Some((selection, item)) = self.selecting.take() {
                self.selectable(&selection, item, cx);
            }
            self.is_for_me = is_for_me(&self.row.message, &*self.known);
        }
        if is_other || has_others {
            show_previews(&self.text, &self.row.message, &*self.known, cx);
            self.show_parts(cx);
        }
        self.permit(cx);
        cx.notify();
        is_other
    }

    fn around(&self, is_compact: bool, cx: &App) -> Around {
        let Row { message, goes_on, is_misplaced, .. } = &self.row;
        let doubt = match message.body {
            Body::Forged => Some(Doubt::Forged),
            _ => is_misplaced.then_some(Doubt::Misplaced),
        };
        let marks = Marks {
            is_edited: message.is_edited,
            has_versions: has_versions(message),
            is_pinned: message.pin.is_some(),
            is_unsigned: message.is_unsigned,
            doubt: doubt.filter(|_| !goes_on),
        };
        let name = (is_compact || !goes_on).then(|| {
            let author = Author::of(message, &*self.known);
            let is_webhook = author.is_webhook();
            let is_bots = message.plain.as_ref().is_some_and(|plain| plain.is_bots);
            let tag = match () {
                () if is_webhook => Some(("chat.message.webhookTag", "chat.message.webhookTitle")),
                () if is_bots => Some(("chat.message.botTag", "chat.message.botTitle")),
                () => None,
            };
            Name {
                words: author.name.unwrap_or_default(),
                shade: author.shade,
                tag: tag.filter(|_| !goes_on).map(|(tag, hint)| (cx.t(tag), cx.t(hint))),
                is_pressed: true,
            }
        });
        let at = (!goes_on).then_some(message.at * 1000);
        // Those after its text are gone with that.
        let marks = if self.is_edited_now && *goes_on { Marks::default() } else { marks };
        Around { name, at, marks, is_compact }
    }
}

fn is_for_me(message: &Message, known: &dyn Known) -> bool {
    let text = message.body.text().map_or("", |text| text);
    // Those in one that was sent on were of the first.
    if Forward::read(text).is_some() {
        return false;
    }
    // In a guild the server says who's called besides.
    let is_called = message.plain.as_ref().is_some_and(|plain| {
        let Plain { calls, .. } = &**plain;
        calls.everyone || calls.roles.iter().any(|role| known.is_my_role(&role.to_string()))
    });
    is_called || mentioned(text).any(|person| known.is_me(person))
}

pub(super) fn show_previews(
    text: &Entity<MessageText>,
    message: &Message,
    known: &dyn Known,
    cx: &mut App,
) {
    let Body::Text(words) = &message.body else { return };
    if let Some(plain) = &message.plain {
        text.update(cx, |text, cx| text.set_plain(plain, cx));
    }
    // Most have none, and never had.
    if words.contains("://") {
        let (previews, is_only_gif) = (message.previews(&known.place()), message.is_only_gif());
        text.update(cx, |text, cx| text.set_previews(previews, is_only_gif, cx));
    }
}

/// What shows a message, with what it says in a text of its own.
pub(super) trait Shows: EventEmitter<Pressed> + Sized + 'static {
    fn text(&self) -> &Entity<MessageText>;
}

impl Shows for MessageRow {
    fn text(&self) -> &Entity<MessageText> {
        &self.text
    }
}

/// The poll it is, if it's one: the one that was drawn `before`, for what's chosen in it.
pub(super) fn polled<V: Shows>(
    message: &Arc<Message>,
    before: Option<Entity<PollCard>>,
    known: &Rc<dyn Known>,
    cx: &mut Context<V>,
) -> Option<Entity<PollCard>> {
    let poll = Poll::read(message.body.text()?)?;
    if let Some(card) = before {
        card.update(cx, |card, cx| card.set(message.clone(), &poll, cx));
        return Some(card);
    }
    let card = cx.new(|_| PollCard::new(message.clone(), &poll, known.clone()));
    cx.subscribe(&card, |_, _, Pressed(target), cx| cx.emit(Pressed(target.clone()))).detach();
    // What's said above it changes too.
    cx.subscribe(&card, |this, _, _: &Closed, cx| {
        this.text().clone().update(cx, |text, cx| text.changed(cx));
    })
    .detach();
    Some(card)
}

/// What it says, opened or not.
pub(super) fn said<V: Shows>(
    message: &Arc<Message>,
    poll: Option<&Entity<PollCard>>,
    known: &Rc<dyn Known>,
    cx: &mut Context<V>,
) -> Entity<MessageText> {
    if message.is_notice() {
        let (message, of) = (message.clone(), known.clone());
        let told = move |cx: &App| lines(&message, &of, cx);
        return heard(cx.new(|cx| MessageText::notice(told, known.clone(), cx)), cx);
    }
    if let Some(card) = poll.cloned() {
        let under = card.clone().into();
        let told = move |cx: &App| card.read(cx).lines(cx);
        return heard(cx.new(|cx| MessageText::card(told, under, known.clone(), cx)), cx);
    }
    let words: SharedString = match &message.body {
        Body::Text(text) => (**text).to_owned().into(),
        Body::Forged => cx.t("groups.messages.forged"),
        _ => cx.t("groups.messages.unreadable"),
    };
    let (files, id) = (message.files.clone(), message.id.stored());
    let made = |cx: &mut Context<MessageText>| {
        let text = MessageText::with_files(&words, files, false, known.clone(), cx);
        text.set_message(id);
        text
    };
    heard(cx.new(made), cx)
}

/// What's pressed in it is told on.
fn heard<V: Shows>(text: Entity<MessageText>, cx: &mut Context<V>) -> Entity<MessageText> {
    cx.subscribe(&text, |_, _, Pressed(target), cx| cx.emit(Pressed(target.clone()))).detach();
    text
}

impl Render for MessageRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_compact = cx.settings().messages == Display::Compact;
        let reactions = self.reactions(window, cx);
        if self.row.message.is_notice() {
            let under = self.thread(window, cx).or(reactions);
            return self.told(under, cx);
        }
        if self.is_blocked() && !self.is_unhidden {
            return self.over(cx).child(self.hidden(cx));
        }
        self.dress(cx);
        let thread = self.thread(window, cx);
        let (colours, dates) = (cx.colours(), cx.dates());
        let Row { message, goes_on, is_followed, .. } = &self.row;
        let message_at = message.at * 1000;
        let at = Moment::here(message_at);
        let exactly = format!("{}, {}", dates.date(at), dates.time_with_seconds(at));
        // At the left, under the pointer only: others say it themselves.
        let time = goes_on.then(|| {
            div()
                .id("time")
                .absolute()
                .left(px(10.))
                .top(px(if is_compact { 0. } else { -1. }))
                .w(if is_compact { px(56.) } else { PICTURE })
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .text_size(SMALL)
                .line_height(crate::message_text::LINE_HEIGHT)
                .text_color(colour(colours.fg_muted))
                .invisible()
                .group_hover("message", |it| it.visible())
                .tooltip(tip(exactly))
                .child(text(dates.time(at)))
        });
        let picture = (!goes_on && !is_compact).then(|| {
            let author = Author::of(message, &*self.known);
            let focus = own_focus("picture".into(), window, cx).tab_stop(true);
            let place = Place::default();
            let (at, name) = (placed(&place), author.name.clone().unwrap_or_default());
            div()
                .id("picture")
                .named_as(|| format!("picture {name}"))
                .role(Role::Button)
                .aria_label(name.clone())
                .track_focus(&focus)
                .absolute()
                .left(px(10.))
                .top(px(6.))
                .cursor_pointer()
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(Pressed(Target::Card(place.get())));
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|_, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        cx.emit(Pressed(Target::PersonMenu(None, event.position)));
                    }),
                )
                .child(at)
                .child(author.face(PICTURE))
                .children(ring(&focus, f32::from(PICTURE) / 2., 0., window, cx))
        });
        // Reactions have their own room under them.
        let is_followed = *is_followed || reactions.is_some();
        let (above, below, gutter) = match (is_compact, goes_on, is_followed) {
            (true, ..) => (1., 1., COMPACT_GUTTER),
            (false, true, true) => (0., 0., GUTTER + 10.),
            (false, true, false) => (0., 4., GUTTER + 10.),
            (false, false, true) => (4., 0., GUTTER + 10.),
            (false, false, false) => (4., 4., GUTTER + 10.),
        };
        let is_sending = matches!(message.id, Id::Sending(_));
        let unsent = matches!(message.id, Id::Unsent(_)).then(|| self.unsent(cx));
        // Under the picture as well, if there is one.
        let begins = if is_compact { COMPACT_GUTTER } else { 10. };
        let only_theirs = self.is_private().then(|| self.only_theirs(cx).ml(px(begins - gutter)));
        let is_private = only_theirs.is_some();
        let is_pointed = self.is_pointed() && !is_private;
        let tools = self.tools(cx).filter(|_| !is_private);
        let id = message.id.stored().unwrap_or_default();
        let message = div()
            .group("message")
            .relative()
            .named_as(|| format!("said {id}"))
            .child(self.watched(cx))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::wants_menu))
            .when(is_sending, |it| it.opacity(0.5))
            .map(|it| {
                let (tint, edge) = match (self.is_answered || is_private, self.is_for_me) {
                    (true, _) => (colours.accent_soft, colours.accent),
                    (_, true) => (colours.action_soft, colours.action),
                    // Also while it's on its buttons.
                    _ => return it.when(is_pointed, |it| it.bg(colour(colours.bg_hover))),
                };
                // Laid over itself under the pointer.
                let tint = || div().absolute().inset_0().bg(colour(tint));
                let bar = div().absolute().left_0().top_0().bottom_0().w(px(2.));
                it.child(tint()).when(is_pointed, |it| it.child(tint())).child(bar.bg(colour(edge)))
            })
            .when_some(self.lit.as_ref(), |it, (times, _)| {
                let light = colour(colours.action).opacity(0.25);
                let fades = Animation::new(LIT).with_easing(|at| at * (2. - at));
                it.child(div().absolute().inset_0().bg(light).with_animation(
                    ("lit", *times),
                    fades,
                    |it, at| it.opacity(1. - at),
                ))
            })
            .when_some(self.used(), |it, used| {
                it.child(command(used, &*self.known, is_compact, cx))
            })
            .when_some(message.parent.as_ref(), |it, parent| {
                let snippet = snippet(parent, &*self.known, is_compact, cx);
                let target = Target::Answered(parent.id);
                let press =
                    move |_: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        cx.emit(Pressed(target.clone()));
                    };
                it.child(snippet.on_click(cx.listener(press)))
            })
            .child(
                div()
                    .relative()
                    .mr(px(12.))
                    .pt(px(above))
                    .pb(px(below))
                    .pl(px(gutter))
                    .pr(px(10.))
                    .children(picture)
                    .children(time)
                    .child(self.text.clone())
                    .children(thread.map(|it| it.mt(px(4.)).mb(px(2.)).ml(px(begins - gutter))))
                    .children(unsent)
                    .children(reactions.map(|it| it.pb(px(4.))))
                    .children(only_theirs),
            )
            .children(tools);
        let hides = (self.is_blocked()).then(|| {
            let hides = div().flex().pl(px(COMPACT_GUTTER)).text_size(px(13.));
            hides.child(self.unhides(cx))
        });
        self.over(cx).child(message).children(hides)
    }
}

impl MessageRow {
    /// The lines over it, if a day starts with it or what's new.
    fn over(&self, cx: &App) -> Div {
        let Row { message, starts_day, starts_new, .. } = &self.row;
        let day = starts_day.then_some(message.at * 1000);
        let shared = px(-self.room_above());
        match day {
            _ if *starts_new => div().child(new_line(day, cx).mt(LINE_ABOVE + shared)),
            Some(day) => div().child(day_line(day, cx).mt(LINE_ABOVE + shared)),
            None => div(),
        }
    }

    pub(super) fn is_pointed(&self) -> bool {
        let is_quiet = self.is_quiet || self.is_beside_edit;
        self.has_menu || !is_quiet && (self.pointed.is_here || self.pointed.is_on_tools)
    }

    /// A bot wrote it to them alone.
    fn is_private(&self) -> bool {
        matches!(self.row.message.id, Id::Private(_))
    }

    /// Which command it answers.
    fn used(&self) -> Option<&Used> {
        self.row.message.plain.as_ref()?.used.as_ref()
    }

    /// Under one that's to them alone.
    fn only_theirs(&self, cx: &mut Context<Self>) -> Div {
        let dismiss = Button::new("dismiss", cx.t("components.dismiss"))
            .kind(Kind::Link)
            .size(Size::Bare)
            .called("dismiss")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(Pressed(Target::Dismiss))));
        div()
            .mt(px(4.))
            .flex()
            .flex_wrap()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(colour(cx.colours().fg_muted))
            .child(text(format!("{}\u{a0}·\u{a0}", cx.t("components.ephemeral"))))
            .child(dismiss)
    }

    /// Under one that couldn't be sent.
    fn unsent(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let does = |name: &'static str, words: SharedString, target: Target| {
            Button::new(name, words).kind(Kind::Link).size(Size::Bare).called(name).on_press(
                cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(Pressed(target.clone()))),
            )
        };
        let label = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                // A little wider than high.
                div().w(px(14.4)).flex().justify_center().child(
                    icon(icon::TRIANGLE_EXCLAMATION)
                        .size(px(11.52))
                        .text_color(colour(colours.danger_text)),
                ),
            )
            .child(text(cx.t("chat.message.notSent")));
        div()
            .id("unsent")
            .role(Role::Status)
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(10.))
            .gap_y(px(4.))
            .mt(px(2.))
            .text_size(px(12.8))
            .line_height(px(19.2))
            .text_color(colour(colours.danger_text))
            .child(label)
            .child(does("retry", cx.t("chat.message.retry"), Target::Retry))
            .child(does("discard", cx.t("common.delete"), Target::Discard))
    }

    /// What the one above leaves between itself and this.
    fn room_above(&self) -> f32 {
        match self.row.above {
            Above::Message => 0.,
            Above::Notice => 8.,
            Above::Change => 6.,
        }
    }

    /// The thread that was started from it.
    fn thread(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let thread = self.row.message.plain.as_ref()?.thread.clone()?;
        let id = thread.id;
        let press = cx.listener(move |_, _: &ClickEvent, _, cx| {
            cx.emit(Pressed(Target::Thread(id)));
        });
        Some(summary(&thread, press, window, cx))
    }

    /// Something that's told of between messages. `under`: what's below it.
    fn told(&self, under: Option<Div>, cx: &mut Context<Self>) -> Div {
        let over = self.over(cx);
        if self.text.update(cx, |text, cx| text.is_empty(cx)) {
            return over;
        }
        let message = &self.row.message;
        let has_line = self.row.starts_day || self.row.starts_new;
        let below = if has_line { LINE_BELOW } else { self.room_above() };
        let notice = notice(message, below, &self.known, self.text.clone(), under, cx);
        if !matches!(message.body, Body::PollEnded { .. }) {
            return over.child(notice);
        }
        // It can be answered.
        let colours = cx.colours();
        let behind = |shade| div().absolute().inset_0().bg(colour(shade));
        over.child(
            div()
                .relative()
                .child(self.watched(cx))
                .when(self.is_answered, |it| {
                    let bar = div().absolute().left_0().top_0().bottom_0().w(px(2.));
                    it.child(behind(colours.accent_soft)).child(bar.bg(colour(colours.accent)))
                })
                .when(self.is_pointed() && !self.is_answered, |it| {
                    it.child(behind(colours.bg_hover))
                })
                .on_mouse_down(MouseButton::Right, cx.listener(Self::wants_menu))
                .child(notice)
                .children(self.tools(cx)),
        )
    }
}
