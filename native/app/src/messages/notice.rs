//! What's told of between messages: a call, a pin, what came of a poll, who came to a group and who left (`CallLogNotice`,
//! `PinNotice` and `PollEndNotice`).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, Div, Pixels, Role, Stateful, Transformation, div, prelude::*, px, radians};
use voicaw_client::chat::{Body, CallLog, Called, Members, Message, Poll, Reaction};
use voicaw_client::dates::Moment;
use voicaw_client::theme::Colour;

use crate::assets::icon;
use crate::known::Known;
use crate::look::Looks;
use crate::message_text::{Kind, NoticeLine as Line, Part, Target};
use crate::ui::{colour, icon, text, tip};

struct Told<'a> {
    message: &'a Message,
    known: &'a dyn Known,
    cx: &'a App,
}

/// Its lines. None if there's nothing to say: it's newer than this app, or can't be so.
pub fn lines(message: &Arc<Message>, known: &Rc<dyn Known>, cx: &App) -> Vec<Line> {
    let told = Told { message, known: &**known, cx };
    match &message.body {
        Body::Call(content) => told.call(content).map(|(_, words)| words).into_iter().collect(),
        Body::Pinned => vec![told.pin()],
        Body::PollEnded { poll, sent_at, votes } => {
            told.poll(poll.as_deref(), *sent_at, votes).unwrap_or_default()
        }
        Body::Members(members) => vec![told.said(told.members(*members))],
        Body::Renamed(name) => vec![told.said(told.renamed(name.as_deref()))],
        Body::Thread(name) => vec![told.thread(name)],
        Body::NewPicture { is_there } => vec![told.said(told.new_picture(*is_there))],
        Body::Text(_) | Body::Unreadable | Body::Forged | Body::Unknown => Vec::new(),
    }
}

impl Told<'_> {
    fn is_mine(&self) -> bool {
        self.known.is_me(&self.message.by.to_string())
    }

    fn by(&self) -> String {
        let name = self.known.person(&self.message.by.to_string());
        name.unwrap_or_else(|| {
            let name = &self.message.by_name;
            if name.is_empty() {
                self.cx.t("groups.log.someone").to_string()
            } else {
                name.to_string()
            }
        })
    }

    fn name(&self, id: i64) -> String {
        let name = self.known.person(&id.to_string());
        name.unwrap_or_else(|| self.cx.t("groups.log.someone").to_string())
    }

    /// Whether they missed it, and what's said.
    fn call(&self, content: &str) -> Option<(bool, Line)> {
        let log = CallLog::read(content)?;
        let (by, other) = (self.by(), self.known.other().map(|id| self.name(id)));
        let called = Called { by: &by, is_mine: self.is_mine(), other: other.as_deref() };
        let words = log.text(&called, self.cx.language());
        Some((log.is_missed(&called), (Kind::Usual, vec![Part::Plain(words)])))
    }

    fn pin(&self) -> Line {
        let of = self.message.parent.as_ref().map(|parent| Target::Answered(parent.id));
        let pieces =
            self.cx.language().pieces("chat.pinNotice.pinned", None, &[("name", &self.by())]);
        let part = |piece: voicaw_client::i18n::Piece| match (piece.tag, &of) {
            (Some("b"), _) => Part::Strong(piece.text),
            (Some("message"), Some(of)) => Part::Does(piece.text, of.clone()),
            _ => Part::Plain(piece.text),
        };
        let mut parts: Vec<_> = pieces.into_iter().map(part).collect();
        if self.known.tells_of_pins() {
            parts.push(Part::Plain(" ".into()));
            parts.push(Part::Does(self.cx.t("chat.pinNotice.seeAll").to_string(), Target::Pins));
        }
        (Kind::Usual, parts)
    }

    fn poll(
        &self,
        poll: Option<&str>,
        sent_at: Option<i64>,
        votes: &[Reaction],
    ) -> Option<Vec<Line>> {
        let Message { at, by, parent, .. } = self.message;
        let poll = Poll::read(poll?).filter(|poll| poll.is_over_when(sent_at, *at))?;
        let ends_at = poll.ends_at(sent_at);
        let poll = poll.with_added(votes, *by, ends_at);
        let tally = poll.tally(votes, ends_at);
        let (winners, most) = tally.winners();
        let language = self.cx.language();
        let values: &voicaw_client::i18n::Values =
            &[("author", &self.by()), ("question", &poll.question)];
        let closed = language.pieces("chat.pollEnd.closed", None, values).into_iter();
        let closed = closed.map(|piece| {
            let is_name = piece.tag.is_some();
            if is_name { Part::Strong(piece.text) } else { Part::Plain(piece.text) }
        });

        // Between them: "A, B and C".
        let mut answers = Vec::new();
        for (index, winner) in winners.iter().enumerate() {
            let is_last = index + 1 == winners.len();
            if index > 0 {
                let key =
                    if is_last { "chat.pollEnd.lastSeparator" } else { "chat.pollEnd.separator" };
                answers.push(Part::Plain(self.cx.t(key).to_string()));
            }
            let answer = &poll.options[*winner];
            answers.extend(answer.emoji.clone().map(Part::Emoji));
            answers.push(Part::Strong(answer.text.clone()));
        }
        let share = tally.share(most);
        let values: &voicaw_client::i18n::Values = &[("share", &share), ("votes", &most)];
        let pieces = match winners.len() {
            0 => language.pieces("chat.pollEnd.nobodyVoted", None, &[]),
            1 => language.pieces("chat.pollEnd.won", Some(tally.cast as u64), values),
            _ => language.pieces("chat.pollEnd.draw", None, values),
        };
        let mut result = Vec::new();
        for piece in pieces {
            if piece.tag.is_some() {
                result.append(&mut answers);
            } else {
                result.push(Part::Plain(piece.text));
            }
        }
        let is_won = winners.len() == 1;
        let mut lines = vec![(Kind::Usual, closed.collect()), (Kind::Result { is_won }, result)];
        if let Some(parent) = parent {
            let words = self.cx.t("chat.pollEnd.view").to_string();
            lines.push((Kind::Link, vec![Part::Does(words, Target::Answered(parent.id))]));
        }
        Some(lines)
    }

    /// It may be called something else by now.
    fn thread(&self, name: &str) -> Line {
        let now = self.message.plain.as_ref().and_then(|plain| plain.thread.as_ref());
        let name = now.map_or(name, |thread| &*thread.name);
        let values: &voicaw_client::i18n::Values = &[("name", &self.by()), ("thread", &name)];
        let pieces = self.cx.language().pieces("guilds.threads.summary.started", None, values);
        let mut parts = vec![Part::Icon(icon::COMMENTS)];
        parts.extend(pieces.into_iter().map(|piece| match piece.tag {
            Some(_) => Part::Strong(piece.text),
            None => Part::Plain(piece.text),
        }));
        parts.push(Part::Plain(" ".into()));
        let all = self.cx.t("guilds.threads.summary.seeAll").to_string();
        parts.push(Part::Link(all, Target::Threads));
        (Kind::Small, parts)
    }

    fn said(&self, words: String) -> Line {
        (Kind::Small, vec![Part::Plain(words)])
    }

    /// As they'd be told: "You ..." of what they did themselves.
    fn told(&self, mine: &'static str, theirs: &'static str, name: Option<&str>) -> String {
        let (by, name) = (self.by(), name.unwrap_or_default());
        let key = if self.is_mine() { mine } else { theirs };
        self.cx.t_with(key, &[("actor", &by), ("target", &name), ("name", &name)]).to_string()
    }

    fn members(&self, members: Members) -> String {
        let is_me = |who: i64| self.known.is_me(&who.to_string());
        match members {
            Members::Created => self.told("groups.log.youCreated", "groups.log.created", None),
            Members::Left => self.told("groups.log.youLeft", "groups.log.left", None),
            Members::Added(who) => {
                let theirs = if is_me(who) { "groups.log.addedYou" } else { "groups.log.added" };
                self.told("groups.log.youAdded", theirs, Some(&self.name(who)))
            }
            Members::Removed(who) => {
                let theirs =
                    if is_me(who) { "groups.log.removedYou" } else { "groups.log.removed" };
                self.told("groups.log.youRemoved", theirs, Some(&self.name(who)))
            }
        }
    }

    /// None: it isn't sure to what.
    fn renamed(&self, name: Option<&str>) -> String {
        match name {
            None => {
                self.told("groups.log.youRenamedUnchecked", "groups.log.renamedUnchecked", None)
            }
            Some("") => self.told("groups.log.youRemovedName", "groups.log.removedName", None),
            name => self.told("groups.log.youRenamed", "groups.log.renamed", name),
        }
    }

    fn new_picture(&self, is_there: bool) -> String {
        if is_there {
            self.told("groups.log.youChangedPicture", "groups.log.changedPicture", None)
        } else {
            self.told("groups.log.youRemovedPicture", "groups.log.removedPicture", None)
        }
    }
}

const SIGN: Pixels = px(40.);

/// Around its lines. `below`: the room that's already between it and what's over it, which two of these share.
/// `under`: what's below its lines.
pub fn notice(
    message: &Arc<Message>,
    below: f32,
    known: &Rc<dyn Known>,
    lines: impl IntoElement,
    under: Option<Div>,
    cx: &App,
) -> Stateful<Div> {
    let colours = cx.colours();
    let top = |own: f32| px((own - below).max(0.));
    let (dates, at) = (cx.dates(), Moment::here(message.at * 1000));
    let exactly = format!("{}, {}", dates.date(at), dates.time_with_seconds(at));
    let sign = |name, side: Pixels, shade: Colour| {
        let icon = icon(name).size(side).text_color(colour(shade));
        let icon = if name == icon::THUMBTACK {
            icon.with_transformation(Transformation::rotate(radians(std::f32::consts::FRAC_PI_4)))
        } else {
            icon
        };
        div().flex_shrink_0().w(SIGN).flex().justify_center().child(icon)
    };
    let it = div().id("notice").role(Role::Group).px(px(20.));
    let beside = |it: Stateful<Div>, top: Pixels, sign| {
        it.flex().mt(top).mb(px(8.)).py(px(4.)).gap(px(12.)).child(sign)
    };
    match &message.body {
        Body::Call(content) => {
            let told = Told { message, known: &**known, cx };
            let is_missed = told.call(content).is_some_and(|(is_missed, _)| is_missed);
            let shade = if is_missed { colours.danger_text } else { colours.online };
            beside(it, top(8.), sign(icon::PHONE, px(16.), shade))
                .items_center()
                .tooltip(tip(exactly))
                .child(div().min_w_0().child(lines))
        }
        Body::Pinned => {
            let time = div()
                .id("time")
                .flex_shrink_0()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(colour(colours.fg_muted))
                .tooltip(tip(exactly))
                .child(text(dates.time(at)));
            beside(it, top(8.), sign(icon::THUMBTACK, px(16.), colours.fg_muted))
                .items_center()
                .child(div().min_w_0().child(lines))
                .child(time)
        }
        Body::PollEnded { .. } => {
            let sign = sign(icon::SQUARE_POLL_HORIZONTAL, px(18.), colours.accent_text);
            // It shares its room with nothing.
            beside(it, px(8.), sign.mt(px(3.))).tooltip(tip(exactly)).child(
                div().min_w_0().child(lines).children(under.map(|it| div().pt(px(4.)).child(it))),
            )
        }
        _ => it
            .mt(top(6.))
            .mb(px(6.))
            .py(px(2.))
            .flex()
            .flex_col()
            .items_center()
            .child(div().max_w_full().child(lines))
            .children(under.map(|it| it.max_w_full().mt(px(4.)))),
    }
}
