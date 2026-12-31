//! A poll's answers, and what's done with them (`Poll.jsx`): choosing among them, or what came of it so far. Its question is
//! text of the message, above this.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, EventEmitter, FontWeight, Pixels, Render,
    Role, SharedString, Stateful, Task, Toggled, Window, div, prelude::*, px, relative,
};
use voicaw_client::chat::{Choice, LONGEST_OPTION, Message, Poll, Tally};
use voicaw_client::editor::Field;

use super::reactions::picture;
use crate::assets::icon;
use crate::button::{Button, Kind as Looking, Size, own_focus, ring};
use crate::clock::now;
use crate::form::{framed, small_field};
use crate::known::Known;
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::message_text::{Kind, NoticeLine, Part, Pressed, Target};
use crate::named::Named;
use crate::ui::{Moves, colour, icon, moving, text, tip, trouble, under_pointer};

const GROWS: Moves = Moves { lasts: Duration::from_millis(200), ease: [0.25, 0.1, 0.25, 1.] };
const RADIUS: f32 = 6.;
/// The longest it's slept: a computer that was asleep isn't wrong for longer.
const LONGEST: i64 = 60_000;

/// It's over, just now.
pub struct Closed;

/// What the server's been asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Doing {
    Vote,
    Answer,
}

pub struct PollCard {
    message: Arc<Message>,
    known: Rc<dyn Known>,
    /// With the answers people added.
    poll: Poll,
    tally: Tally,
    /// Those they voted for.
    mine: Vec<usize>,
    ends_at: Option<i64>,
    /// By their ids: they can be changed while somebody chooses.
    chosen: Vec<String>,
    shows_results: bool,
    /// Nothing can be done: only what this device kept is shown.
    is_kept: bool,
    /// Nothing new can be written in the chat, which an answer would be.
    is_closed: bool,
    doing: Option<Doing>,
    /// The answer somebody's adding, and why that isn't possible.
    answer: Option<Entity<MessageBox>>,
    trouble: Option<SharedString>,
    waiting: Option<Task<()>>,
    /// Who chose what is asked for.
    is_revealing: bool,
}

impl EventEmitter<Pressed> for PollCard {}
impl EventEmitter<Closed> for PollCard {}

impl PollCard {
    /// `poll`: what `message` says.
    pub fn new(message: Arc<Message>, poll: &Poll, known: Rc<dyn Known>) -> Self {
        let mut this = Self {
            message,
            known,
            poll: poll.clone(),
            tally: Tally { voters: Vec::new(), people: 0, cast: 0 },
            mine: Vec::new(),
            ends_at: None,
            chosen: Vec::new(),
            shows_results: false,
            is_kept: false,
            is_closed: false,
            doing: None,
            answer: None,
            trouble: None,
            waiting: None,
            is_revealing: false,
        };
        this.count(poll);
        this
    }

    /// The same message with other votes, or with its poll changed.
    pub fn set(&mut self, message: Arc<Message>, poll: &Poll, cx: &mut Context<Self>) {
        self.message = message;
        self.count(poll);
        self.waiting = None;
        self.is_revealing &= self.withheld().is_some();
        cx.notify();
    }

    /// How many voted, where the server doesn't say who.
    fn withheld(&self) -> Option<usize> {
        self.message.plain.as_ref()?.hidden_voters.filter(|_| self.poll.is_hidden)
    }

    fn people(&self) -> usize {
        // Their own vote can be here before the server has counted it.
        self.withheld().unwrap_or(self.tally.people).max(usize::from(!self.mine.is_empty()))
    }

    fn count(&mut self, poll: &Poll) {
        let Message { at, by, reactions, .. } = &*self.message;
        self.ends_at = poll.ends_at(Some(*at));
        self.poll = poll.with_added(reactions, *by, self.ends_at);
        self.tally = self.poll.tally(reactions, self.ends_at);
        let is_me = |by: &i64| self.known.is_me(&by.to_string());
        let voters = self.tally.voters.iter().enumerate();
        self.mine = voters.filter(|(_, by)| by.iter().any(is_me)).map(|(at, _)| at).collect();
        self.chosen.retain(|id| self.poll.options.iter().any(|one| one.id == *id));
        if !self.mine.is_empty() {
            self.chosen.clear();
            self.shows_results = false;
        }
    }

    /// Somebody's in the middle of something here.
    pub fn is_used(&self, cx: &App) -> bool {
        let is_answering = |it: &Entity<MessageBox>| !it.read(cx).editor().text().is_empty();
        self.shows_results
            || !self.chosen.is_empty()
            || self.doing.is_some()
            || self.answer.as_ref().is_some_and(is_answering)
    }

    pub fn set_kept(&mut self, is_kept: bool, is_closed: bool, cx: &mut Context<Self>) {
        if (self.is_kept, self.is_closed) != (is_kept, is_closed) {
            (self.is_kept, self.is_closed) = (is_kept, is_closed);
            cx.notify();
        }
    }

    /// What was asked for was done, or why it wasn't: then what's chosen or typed stays, to try again.
    pub fn done(&mut self, done: &Result<(), SharedString>, cx: &mut Context<Self>) {
        match (self.doing.take(), done) {
            (Some(Doing::Vote), Ok(())) => {
                self.chosen.clear();
                self.shows_results = false;
            }
            // It isn't chosen: it would look voted for.
            (Some(Doing::Answer), Ok(())) => {
                self.trouble = None;
                if let Some(answer) = &self.answer {
                    answer.update(cx, |answer, cx| answer.empty(cx));
                }
            }
            (Some(Doing::Answer), Err(why)) => self.trouble = Some(why.clone()),
            (Some(Doing::Vote), Err(_)) | (None, _) => {}
        }
        cx.notify();
    }

    fn vote(&mut self, chosen: Vec<String>, cx: &mut Context<Self>) {
        self.doing = Some(Doing::Vote);
        cx.emit(Pressed(Target::Vote(chosen)));
        cx.notify();
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let Some(answer) = self.answer.as_ref().filter(|_| self.doing.is_none()) else { return };
        let answer = answer.read(cx).editor().text().to_owned();
        self.trouble = self.poll.answer_trouble(&answer, cx.language()).map(Into::into);
        if self.trouble.is_none() {
            self.doing = Some(Doing::Answer);
            cx.emit(Pressed(Target::AddAnswer(answer)));
        }
        cx.notify();
    }

    /// For an answer of anybody's, under the others.
    fn adding(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.answer.is_none() {
            let (label, hint) =
                (cx.t("chat.poll.addAnswerLabel"), cx.t("chat.poll.addAnswerPlaceholder"));
            let field = small_field(Field::Line, label, hint, Some(LONGEST_OPTION), window, cx);
            cx.subscribe(&field, |this, _, event, cx| match event {
                BoxEvent::Submitted => this.add(cx),
                BoxEvent::Changed { edited: true } => {
                    this.trouble = None;
                    cx.notify();
                }
                _ => {}
            })
            .detach();
            self.answer = Some(field);
        }
        let answer = self.answer.as_ref();
        let is_blank = answer.is_none_or(|it| it.read(cx).editor().text().trim().is_empty());
        let answer = answer.map(|it| framed(it, window, cx).flex_1().min_w_0().named("add-answer"));
        let add = Button::new("add", cx.t("chat.poll.addAnswer"))
            .kind(Looking::Secondary)
            .size(Size::Small)
            .called("add-it")
            .disabled(self.doing.is_some() || is_blank)
            .on_press(cx.listener(|this, _, _, cx| this.add(cx)));
        let line = div().flex().items_center().gap(px(6.)).children(answer);
        let line = line.child(div().flex_none().line_height(px(21.)).child(add));
        let why = self.trouble.clone().map(|why| trouble(why, cx).mt(px(6.)));
        div().mt(px(6.)).child(line).children(why)
    }

    /// Takes one out that was added, after asking.
    fn take_out(
        &self,
        option: &Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colours = cx.colours();
        let (lit, danger) = (colour(colours.bg_elevated_hover), colour(colours.danger_text));
        let id = SharedString::from(format!("take-out-{}", option.id));
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(self.doing.is_none());
        let answer = option.id.clone();
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(cx.t_with("chat.poll.removeAnswerOf", &[("answer", &option.text)]))
            .tooltip(tip(cx.t("chat.poll.removeAnswer")))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .text_size(px(20.))
            .line_height(px(20.))
            .text_color(colour(colours.fg_muted))
            .cursor_pointer()
            .child(under_pointer())
            .when(self.doing.is_none(), |it| {
                it.hover(|it| it.bg(lit).text_color(danger)).on_click(cx.listener(
                    move |_, _, _, cx| {
                        cx.emit(Pressed(Target::RemoveAnswer(answer.clone())));
                    },
                ))
            })
            .child(text("×"))
            .children(ring(&focus, 4., 0., window, cx))
    }

    fn is_over(&self) -> bool {
        self.poll.is_over(Some(self.message.at), now() / 1000)
    }

    /// Who chose what isn't to be seen yet.
    fn is_hidden(&self) -> bool {
        self.poll.is_hidden && (!self.is_over() || self.withheld().is_some())
    }

    /// The question, and how it's answered.
    pub fn lines(&self, cx: &App) -> Vec<NoticeLine> {
        let how =
            if self.poll.is_multiple { "chat.poll.selectMany" } else { "chat.poll.selectOne" };
        let mut hint = cx.t(how).to_string();
        let also = [
            (self.poll.round.is_some(), "chat.poll.openHint"),
            (self.poll.is_hidden && !self.is_over(), "chat.poll.hiddenHint"),
        ];
        for (_, key) in also.into_iter().filter(|(is_so, _)| *is_so) {
            hint.push_str(" · ");
            hint.push_str(&cx.t(key));
        }
        let question = self.poll.question.clone();
        vec![(Kind::Question, vec![Part::Plain(question)]), (Kind::Hint, vec![Part::Plain(hint)])]
    }

    fn choose(&mut self, id: &str, cx: &mut Context<Self>) {
        let is_chosen = self.chosen.iter().any(|one| one == id);
        if self.poll.is_multiple {
            self.chosen.retain(|one| one != id);
        } else {
            self.chosen.clear();
        }
        if !is_chosen {
            self.chosen.push(id.to_owned());
        }
        cx.notify();
    }

    /// Draws it again once how long is left reads differently, and when it's over.
    fn wait(&mut self, cx: &mut Context<Self>) {
        if self.withheld().is_some() && self.is_over() && !self.is_kept && !self.is_revealing {
            self.is_revealing = true;
            cx.emit(Pressed(Target::Reveal));
        }
        let left = self.ends_at.map_or(0, |at| at.saturating_mul(1000) - now());
        if left <= 0 || self.waiting.is_some() || self.is_over() {
            return;
        }
        let unit = match left / 1000 {
            86400.. => 86_400_000,
            3600.. => 3_600_000,
            60.. => 60_000,
            _ => i64::MAX,
        };
        let wait = (left % unit).min(LONGEST) + 20;
        let wait = Duration::from_millis(wait.unsigned_abs());
        self.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                this.waiting = None;
                if this.is_over() {
                    cx.emit(Closed);
                }
                cx.notify();
            });
        }));
    }

    /// Its text, and who added it if that's not whose poll it is.
    fn words(&self, option: &Choice, is_leading: bool, cx: &App) -> Div {
        let by = option.added.as_ref().map(|added| added.by).filter(|by| *by != self.message.by);
        let by = by.map(|by| {
            let id = by.to_string();
            let name = self.known.person(&id);
            let name = name.unwrap_or_else(|| cx.t("chat.reactions.someone").to_string());
            let by = if self.known.is_me(&id) {
                cx.t("chat.poll.addedByYou")
            } else {
                cx.t_with("chat.poll.addedBy", &[("name", &name)])
            };
            div()
                .text_size(px(11.))
                .line_height(px(17.6))
                .font_weight(FontWeight::NORMAL)
                .text_color(colour(cx.colours().fg_muted))
                .child(text(by))
        });
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .when(is_leading, |it| it.font_weight(FontWeight::SEMIBOLD))
            .child(text(option.text.clone()))
            .children(by)
    }

    /// What every answer looks like, before what's special to it.
    fn plain(&self, id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
        let colours = cx.colours();
        div()
            .id(id)
            .relative()
            .w_full()
            .min_h(px(40.))
            .flex()
            .items_center()
            .gap(px(10.))
            .py(px(8.))
            .px(px(10.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS))
            .bg(colour(colours.bg_subtle))
    }

    fn emoji(&self, option: &Choice) -> Option<Div> {
        let one = option.emoji.as_deref()?;
        Some(div().relative().flex_none().child(picture(one, px(20.), &*self.known)))
    }

    /// One to choose or not.
    fn to_choose(
        &self,
        option: &Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const SIDE: Pixels = px(18.);
        let colours = cx.colours();
        let is_chosen = self.chosen.contains(&option.id);
        let (accent, front) = (colour(colours.accent), colour(colours.on_accent));
        let id = ElementId::from(SharedString::from(option.id.clone()));
        let focus = own_focus(id.clone(), window, cx).tab_stop(true);
        let check = div()
            .relative()
            .flex_none()
            .size(SIDE)
            .flex()
            .items_center()
            .justify_center()
            .border_2()
            .map(|it| if self.poll.is_multiple { it.rounded(px(4.)) } else { it.rounded_full() })
            .border_color(colour(colours.fg_muted))
            .when(is_chosen, |it| {
                let mark = icon(icon::CHECK).size(px(9.)).text_color(front);
                it.border_color(accent).bg(accent).child(mark)
            });
        let role = if self.poll.is_multiple { Role::CheckBox } else { Role::RadioButton };
        let chosen = option.id.clone();
        self.plain(id, cx)
            .role(role)
            .aria_label(option.text.clone())
            .aria_toggled(if is_chosen { Toggled::True } else { Toggled::False })
            .track_focus(&focus)
            .cursor_pointer()
            .child(under_pointer())
            .when(is_chosen, |it| {
                let behind = colour(colours.bg_subtle).blend(accent.opacity(0.18));
                it.border_color(accent).bg(behind)
            })
            .hover(|it| it.border_color(colour(colours.border_light)))
            .when(self.doing.is_none(), |it| {
                it.on_click(cx.listener(move |this, _, _, cx| this.choose(&chosen, cx)))
            })
            .child(check)
            .children(self.emoji(option))
            .child(self.words(option, false, cx))
            .children(ring(&focus, RADIUS, 1., window, cx))
            .into_any_element()
    }

    /// One with how many chose it, or only whether they did themselves.
    fn result(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let option = &self.poll.options[at];
        let is_mine = self.mine.contains(&at);
        let id = SharedString::from(format!("result-{}", option.id));
        let mark = is_mine.then(|| {
            div()
                .id("mine")
                .relative()
                .flex_none()
                .tooltip(tip(cx.t("chat.poll.yourVote")))
                .child(icon(icon::CHECK).size(px(10.)).text_color(colour(colours.fg)))
        });
        let line =
            |it: Stateful<Div>| it.when(is_mine, |it| it.border_color(colour(colours.accent)));
        if self.is_hidden() {
            let mark = mark.map(|it| it.role(Role::Image).aria_label(cx.t("chat.poll.yourVote")));
            return line(self.plain(id, cx))
                .children(self.emoji(option))
                .child(self.words(option, false, cx))
                .children(mark)
                .into_any_element();
        }
        let votes = self.tally.voters[at].len();
        let (winners, _) = self.tally.winners();
        let share = self.tally.share(votes);
        #[expect(clippy::cast_precision_loss, reason = "0 to 100")]
        let wide = moving(("share", at), share as f32 / 100., GROWS, window, cx);
        let shade = if is_mine {
            colour(colours.accent).opacity(0.4)
        } else {
            colour(colours.fg_muted).opacity(0.16)
        };
        // Its corners are those of what it's in, inside the line.
        let bar = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(relative(wide))
            .rounded_l(px(RADIUS - 1.))
            .when(wide > 0.99, |it| it.rounded_r(px(RADIUS - 1.)))
            .bg(shade);
        let key = if is_mine { "chat.poll.optionLabelMine" } else { "chat.poll.optionLabel" };
        let label = cx.t_count(key, votes as u64, &[("answer", &option.text)]);
        let count = cx.t_count("chat.poll.optionCount", votes as u64, &[("share", &share)]);
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
        let pressed = option.id.clone();
        line(self.plain(id, cx))
            .role(Role::Button)
            .aria_label(label)
            .track_focus(&focus)
            .cursor_pointer()
            .child(under_pointer())
            .hover(|it| it.border_color(colour(colours.border_light)))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(Pressed(Target::Voters(pressed.clone())));
            }))
            .child(bar)
            .children(self.emoji(option))
            .child(self.words(option, winners.contains(&at), cx))
            .children(mark)
            .child(
                div()
                    .relative()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(colour(colours.fg_muted))
                    .child(text(count)),
            )
            .children(ring(&focus, RADIUS, 1., window, cx))
            .into_any_element()
    }

    /// How many voted and how long is left.
    fn status(&self, cx: &App) -> Div {
        let mut status = if self.is_hidden() {
            cx.t_count("chat.poll.voters", self.people() as u64, &[])
        } else {
            cx.t_count("chat.poll.votes", self.tally.cast as u64, &[])
        }
        .to_string();
        let is_over = self.is_over();
        if is_over {
            status.push_str(" · ");
        } else if let Some(ends_at) = self.ends_at {
            let left = Poll::time_left(ends_at - now().div_euclid(1000), cx.language());
            status.push_str(&format!(" · {left}"));
        }
        let closed = is_over.then(|| {
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colour(cx.colours().fg))
                .child(text(cx.t("chat.poll.closed")))
        });
        let asking =
            self.is_revealing.then(|| text(format!(" · {}", cx.t("chat.poll.gettingResults"))));
        let status = div().mr_auto().flex().flex_wrap().child(text(status));
        status.children(closed).children(asking)
    }
}

/// Less than a button: its words.
fn link(
    id: &'static str,
    words: SharedString,
    press: impl Fn(&mut PollCard, &mut Context<PollCard>) + 'static,
    window: &mut Window,
    cx: &mut Context<PollCard>,
) -> Stateful<Div> {
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(words.clone())
        .track_focus(&focus)
        .relative()
        .flex_none()
        .whitespace_nowrap()
        .text_size(px(13.))
        .line_height(px(20.8))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(cx.colours().fg))
        .cursor_pointer()
        .child(under_pointer())
        .hover(|it| it.underline())
        .on_click(cx.listener(move |this, _, _, cx| press(this, cx)))
        .child(text(words))
        .children(ring(&focus, 2., 0., window, cx))
}

impl Render for PollCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.wait(cx);
        let (has_voted, is_over) = (!self.mine.is_empty(), self.is_over());
        // Not one that's still being sent.
        let can_vote = self.message.id.stored().is_some() && !is_over && !self.is_kept;
        let shows_results = has_voted || self.shows_results || !can_vote;
        let answers = (0..self.poll.options.len()).map(|at| {
            if shows_results {
                self.result(at, window, cx)
            } else {
                let option = &self.poll.options[at];
                let is_me = |by: i64| self.known.is_me(&by.to_string());
                let hidden = self.is_hidden().then(|| self.people() > usize::from(has_voted));
                let (by, moderates) = (self.message.by, self.known.may().moderate);
                let choice = div().flex_1().min_w_0().child(self.to_choose(option, window, cx));
                let can_take =
                    self.poll.can_take_out(at, by, is_me, moderates, &self.tally, hidden);
                let out = can_take.then(|| self.take_out(option, window, cx).named("take-out"));
                let row = div().flex().items_center().gap(px(4.)).child(choice).children(out);
                row.into_any_element()
            }
        });
        let answers: Vec<_> = answers.collect();
        let group = if self.poll.is_multiple { Role::Group } else { Role::RadioGroup };
        let answers = div()
            .id("answers")
            .role(if shows_results { Role::Group } else { group })
            .aria_label(cx.t_with("chat.poll.label", &[("question", &self.poll.question)]))
            .flex()
            .flex_col()
            .gap(px(6.))
            .text_size(px(14.))
            .line_height(px(22.4))
            .children(answers);
        let can_add =
            can_vote && !shows_results && self.poll.round.is_some() && !self.poll.is_full();
        let can_add = can_add && !self.is_closed;
        let adding = can_add.then(|| self.adding(window, cx));

        let is_mine = self.known.is_me(&self.message.by.to_string());
        let mut links = Vec::new();
        if can_vote && is_mine {
            let end = |_: &mut Self, cx: &mut Context<Self>| cx.emit(Pressed(Target::EndPoll));
            // As large, and as far from the others, as in today's app.
            let danger = colour(cx.colours().danger_text);
            let end = link("end", cx.t("chat.poll.end"), end, window, cx);
            let end =
                end.my(px(8.)).py(px(4.)).px(px(20.)).text_size(px(14.)).line_height(px(22.4));
            links.push(end.text_color(danger).named("poll-end").into_any_element());
        }
        if can_vote && !shows_results && !self.is_hidden() {
            let show = |this: &mut Self, cx: &mut Context<Self>| {
                this.shows_results = true;
                cx.notify();
            };
            let show = link("show", cx.t("chat.poll.showResults"), show, window, cx);
            links.push(show.named("poll-show").into_any_element());
        }
        if can_vote && has_voted {
            let remove = |this: &mut Self, cx: &mut Context<Self>| {
                if this.doing.is_none() {
                    this.vote(Vec::new(), cx);
                }
            };
            let remove = link("remove", cx.t("chat.poll.removeVote"), remove, window, cx);
            links.push(remove.named("poll-remove").into_any_element());
        }
        if can_vote && shows_results && !has_voted {
            let back = |this: &mut Self, cx: &mut Context<Self>| {
                this.shows_results = false;
                cx.notify();
            };
            let back = link("back", cx.t("chat.poll.backToVote"), back, window, cx);
            links.push(back.named("poll-back").into_any_element());
        }
        let vote = (can_vote && !shows_results).then(|| {
            Button::new("vote", cx.t("chat.poll.vote"))
                .size(Size::Small)
                .at_least(64.)
                .called("vote")
                .disabled(self.chosen.is_empty() || self.doing.is_some())
                .on_press(cx.listener(|this, _, _, cx| this.vote(this.chosen.clone(), cx)))
        });
        let footer = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .min_h(px(30.))
            .mt(px(10.))
            .text_size(px(12.))
            .line_height(px(19.2))
            .text_color(colour(cx.colours().fg_muted))
            .child(self.status(cx))
            .children(links)
            .children(vote.map(|it| div().flex_none().line_height(px(21.)).child(it)));
        div().child(answers).children(adding).child(footer)
    }
}
