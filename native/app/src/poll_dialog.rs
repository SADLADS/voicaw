//! Making a poll, or changing one (`PollDialog.jsx`).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, DismissEvent, Div, Entity, EventEmitter,
    FocusHandle, Focusable, Pixels, Render, Role, ScrollHandle, SharedString, Task, Window, div,
    prelude::*, px, size,
};
use voicaw_client::chat::{
    Answer, Choice, DURATIONS, LONGEST_OPTION, LONGEST_QUESTION, MOST_OPTIONS, Poll, new_id,
};
use voicaw_client::editor::Field;
use voicaw_client::theme::TEXT_SM;

use crate::assets::icon;
use crate::button::{Button, Kind, Size};
use crate::choices::{Select, Toggle};
use crate::dialog::{self, Dialog, actions, body};
use crate::emoji_picker::{self, EmojiPicker, Picked};
use crate::form::framed_on_dialog;
use crate::look::Looks;
use crate::menu::Picked as Done;
use crate::message_box::{Around, BoxEvent, MessageBox};
use crate::messages::picture;
use crate::named::Named;
use crate::ui::{TEXT, colour, icon, placed, text, tip, trouble, under_pointer};

/// A day, unless something else is chosen.
const LASTS: i64 = 24 * 3600;

type Submit = Rc<dyn Fn(Poll, &mut App) -> Done>;
type Place = Rc<Cell<Bounds<Pixels>>>;

/// One of the answers. Those that are empty are left out.
struct Row {
    key: usize,
    /// Of the one it was.
    id: Option<String>,
    emoji: Option<String>,
    words: Entity<MessageBox>,
    emoji_button: Place,
}

struct Picking {
    /// For which row.
    key: usize,
    picker: Entity<EmojiPicker>,
}

/// What the keyboard can be at, to scroll there.
#[derive(Default)]
struct Stops(Vec<(FocusHandle, Place)>);

impl Stops {
    fn at(&mut self, index: usize, focus: &FocusHandle, it: Div) -> Div {
        if self.0.len() <= index {
            self.0.push((focus.clone(), Rc::default()));
        }
        self.0[index].0 = focus.clone();
        it.relative().child(placed(&self.0[index].1))
    }
}

struct PollDialog {
    /// None: another one is made.
    poll: Option<Poll>,
    /// How many answers people added.
    added: usize,
    around: Rc<dyn Around>,
    question: Entity<MessageBox>,
    rows: Vec<Row>,
    next_key: usize,
    is_multiple: bool,
    is_open: bool,
    is_hidden: bool,
    lasts: Option<i64>,
    picking: Option<Picking>,
    submit: Submit,
    doing: Option<Task<()>>,
    trouble: Option<SharedString>,
    scroll: ScrollHandle,
    stops: Stops,
    /// What had the keyboard when it was last drawn.
    focused: Option<FocusHandle>,
    /// The button that adds one, the duration and the three that are ticked.
    handles: [FocusHandle; 5],
}

impl EventEmitter<DismissEvent> for PollDialog {}

impl Focusable for PollDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.question.focus_handle(cx)
    }
}

/// Opens it. `poll`: one that's changed, and how many answers were added to it. `submit` posts or saves it; it's closed once
/// that's done.
pub fn show_poll_dialog(
    poll: Option<(Poll, usize)>,
    around: Rc<dyn Around>,
    submit: impl Fn(Poll, &mut App) -> Done + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let is_new = poll.is_none();
    let title =
        cx.t(if is_new { "chat.pollDialog.createTitle" } else { "chat.pollDialog.editTitle" });
    let inside = cx.new(|cx| PollDialog::new(poll, around, Rc::new(submit), window, cx));
    let over = inside.downgrade();
    let dialog = cx.new(|cx| {
        // While an emoji's picked, what would close it only closes that.
        Dialog::new(title, inside, cx).unless(move |window, cx| {
            over.update(cx, |this, cx| this.close_picker(window, cx)).unwrap_or(false)
        })
    });
    dialog::open(dialog, window, cx);
}

fn trimmed(field: &Entity<MessageBox>, cx: &App) -> String {
    field.read(cx).editor().text().trim().to_owned()
}

impl PollDialog {
    fn new(
        poll: Option<(Poll, usize)>,
        around: Rc<dyn Around>,
        submit: Submit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (poll, added) = poll.map_or((None, 0), |(poll, added)| (Some(poll), added));
        let of = poll.as_ref();
        let question = {
            let asked = of.map_or("", |poll| &poll.question);
            let (label, hint) =
                (cx.t("chat.pollDialog.question"), cx.t("chat.pollDialog.questionPlaceholder"));
            Self::field(Field::Line, asked, LONGEST_QUESTION, [label, hint], window, cx)
        };
        let mut this = Self {
            added,
            around,
            question,
            rows: Vec::new(),
            next_key: 0,
            is_multiple: of.is_some_and(|poll| poll.is_multiple),
            is_open: of.is_some_and(|poll| poll.round.is_some()),
            is_hidden: of.is_some_and(|poll| poll.is_hidden),
            lasts: of.map_or(Some(LASTS), |poll| poll.lasts),
            picking: None,
            submit,
            doing: None,
            trouble: None,
            scroll: ScrollHandle::new(),
            stops: Stops::default(),
            focused: None,
            handles: std::array::from_fn(|_| cx.focus_handle()),
            poll: None,
        };
        match &poll {
            Some(poll) => poll.options.iter().for_each(|one| this.add_row(Some(one), window, cx)),
            None => (0..2).for_each(|_| this.add_row(None, window, cx)),
        }
        this.poll = poll;
        this
    }

    fn field(
        kind: Field,
        said: &str,
        longest: usize,
        [label, hint]: [SharedString; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<MessageBox> {
        let field = cx.new(|cx| {
            let mut field = MessageBox::field(kind, said, Some(longest), label, hint, window, cx);
            field.set_padding(size(px(12.), px(6.)));
            if kind == Field::Wrapped {
                field.set_text(px(TEXT), px(22.));
            }
            field
        });
        cx.subscribe(&field, |this, _, event, cx| match event {
            BoxEvent::Submitted => this.submit(cx),
            BoxEvent::Changed { edited: true } => cx.notify(),
            _ => {}
        })
        .detach();
        field
    }

    fn add_row(&mut self, one: Option<&Choice>, window: &mut Window, cx: &mut Context<Self>) {
        let number = (self.rows.len() + 1).to_string();
        let label = cx.t_with("chat.pollDialog.answer", &[("number", &number)]);
        let hint = cx.t("chat.pollDialog.answerPlaceholder");
        let said = one.map_or("", |one| &one.text);
        let words = Self::field(Field::Wrapped, said, LONGEST_OPTION, [label, hint], window, cx);
        let (id, emoji) = one.map(|one| (one.id.clone(), one.emoji.clone())).unzip();
        let emoji = emoji.flatten();
        self.rows.push(Row { key: self.next_key, id, emoji, words, emoji_button: Rc::default() });
        self.next_key += 1;
    }

    fn remove_row(&mut self, key: usize, cx: &mut Context<Self>) {
        self.rows.retain(|row| row.key != key);
        for (at, row) in self.rows.iter().enumerate() {
            let number = (at + 1).to_string();
            let label = cx.t_with("chat.pollDialog.answer", &[("number", &number)]);
            row.words.update(cx, |words, _| words.set_label(label));
        }
        cx.notify();
    }

    fn answers(&self, cx: &App) -> Vec<Answer> {
        let answers = self.rows.iter().map(|row| Answer {
            id: row.id.clone(),
            text: trimmed(&row.words, cx),
            emoji: row.emoji.clone(),
        });
        answers.filter(|one| !one.text.is_empty()).collect()
    }

    /// Whether one was open.
    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(open) = &self.picking else { return false };
        open.picker.clone().update(cx, |picker, cx| picker.close(window, cx));
        true
    }

    /// Again for the same one: not any more.
    fn pick_emoji(&mut self, key: usize, window: &mut Window, cx: &mut Context<Self>) {
        let is_same = self.picking.as_ref().is_some_and(|open| open.key == key);
        if self.close_picker(window, cx) && is_same {
            return;
        }
        let Some(row) = self.rows.iter().find(|row| row.key == key) else { return };
        let (known, opener) = (self.around.clone(), row.emoji_button.clone());
        let picker = cx.new(|cx| EmojiPicker::new(known, opener, window, cx));
        cx.subscribe(&picker, move |this, picker, picked, cx| {
            match picked {
                Picked::Emoji(emoji) => this.set_emoji(key, Some(emoji.clone())),
                // It was made without them.
                Picked::Gif(_) => {}
                Picked::Closed => {
                    this.picking.take_if(|it| it.picker == picker);
                }
            }
            cx.notify();
        })
        .detach();
        self.picking = Some(Picking { key, picker });
        cx.notify();
    }

    fn set_emoji(&mut self, key: usize, emoji: Option<String>) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.key == key) {
            row.emoji = emoji;
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let (question, answers) = (trimmed(&self.question, cx), self.answers(cx));
        if question.is_empty() || answers.is_empty() || self.doing.is_some() {
            return;
        }
        let poll = match &self.poll {
            Some(poll) => poll.edited(&question, &answers),
            None => Poll {
                question,
                is_multiple: self.is_multiple,
                round: self.is_open.then(new_id),
                is_hidden: self.is_hidden,
                lasts: self.lasts,
                ended_at: None,
                options: answers
                    .into_iter()
                    .map(|one| Choice {
                        id: new_id(),
                        text: one.text,
                        emoji: one.emoji,
                        added: None,
                    })
                    .collect(),
            },
        };
        self.trouble = None;
        let done = (self.submit.clone())(poll, cx);
        self.doing = Some(cx.spawn(async move |this, cx| {
            let done = done.await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                this.doing = None;
                match done {
                    Ok(()) => cx.emit(DismissEvent),
                    Err(why) => {
                        this.trouble = Some(why);
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }

    /// What's lost if it's saved like this.
    fn warning(&self, question: &str, answers: &[Answer]) -> Option<&'static str> {
        let poll = self.poll.as_ref()?;
        let is_open = poll.round.is_some();
        let is_changed = |one: &Answer| {
            let before = poll.options.iter().find(|it| Some(&it.id) == one.id.as_ref());
            before.is_some_and(|it| it.text != one.text || it.emoji != one.emoji)
        };
        if question != poll.question {
            let open = "chat.pollDialog.questionChangedOpen";
            Some(if is_open { open } else { "chat.pollDialog.questionChanged" })
        } else if poll.loses_votes(question, answers) {
            let open = "chat.pollDialog.hiddenChangedOpen";
            Some(if is_open { open } else { "chat.pollDialog.hiddenChanged" })
        } else {
            answers.iter().any(is_changed).then_some("chat.pollDialog.changedHint")
        }
    }

    /// The emoji before an answer, or for choosing one.
    fn emoji(&self, at: usize, cx: &mut Context<Self>) -> Div {
        let row = &self.rows[at];
        let (key, number) = (row.key, (at + 1).to_string());
        let colours = cx.colours();
        let (lit, front) = (colour(colours.border_light), colour(colours.fg));
        let is_open = self.picking.as_ref().is_some_and(|open| open.key == key);
        let (name, tells) = match row.emoji {
            Some(_) => ("chat.pollDialog.changeEmojiOf", "chat.pollDialog.changeEmoji"),
            None => ("chat.pollDialog.addEmojiTo", "chat.pollDialog.addEmoji"),
        };
        let shade = if is_open { front } else { colour(colours.fg_muted) };
        let shown = match &row.emoji {
            Some(emoji) => picture(emoji, px(22.), &*self.around).into_any_element(),
            None => icon(icon::FACE_SMILE).size(px(18.)).text_color(shade).into_any_element(),
        };
        let button = div()
            .id(("emoji", key))
            .role(Role::Button)
            .aria_label(cx.t_with(name, &[("number", &number)]))
            .aria_expanded(is_open)
            .tooltip(tip(cx.t(tells)))
            .size(px(38.))
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(if is_open { lit } else { colour(colours.border_dark) })
            .rounded(px(6.))
            .bg(colour(colours.bg_subtle))
            .cursor_pointer()
            .hover(|it| it.border_color(lit))
            .on_click(cx.listener(move |this, _, window, cx| this.pick_emoji(key, window, cx)))
            .child(placed(&row.emoji_button))
            .child(shown)
            .named("answer-emoji");
        let danger = (colour(colours.danger), colour(colours.on_accent));
        let clear = row.emoji.as_ref().map(|_| {
            let clear = div()
                .id(("no-emoji", key))
                .role(Role::Button)
                .aria_label(cx.t_with("chat.pollDialog.removeEmojiOf", &[("number", &number)]))
                .tooltip(tip(cx.t("chat.pollDialog.removeEmoji")))
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(colour(colours.bg_hover))
                .text_color(front)
                .text_size(px(13.))
                .line_height(px(13.))
                .cursor_pointer()
                .occlude()
                .hover(|it| it.bg(danger.0).text_color(danger.1))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_emoji(key, None);
                    cx.notify();
                }))
                .child(text("×"));
            div().absolute().top(px(-6.)).right(px(-6.)).child(clear.named("no-emoji"))
        });
        div().relative().flex_none().child(button).children(clear)
    }

    fn row(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let emoji = self.emoji(at, cx);
        let row = &self.rows[at];
        let (key, number) = (row.key, (at + 1).to_string());
        let focus = row.words.focus_handle(cx);
        let words = framed_on_dialog(&row.words, window, cx).flex_1().min_w_0().min_h(px(38.));
        let words = self.stops.at(at + 1, &focus, words).named("answer");
        let colours = cx.colours();
        let (lit, danger) = (colour(colours.bg_elevated_hover), colour(colours.danger_text));
        let remove = div()
            .id(("remove", key))
            .role(Role::Button)
            .aria_label(cx.t_with("chat.pollDialog.removeAnswerNumber", &[("number", &number)]))
            .tooltip(tip(cx.t("chat.pollDialog.removeAnswer")))
            .relative()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .text_size(px(20.))
            .line_height(px(20.))
            .text_color(colour(colours.fg_muted))
            .cursor_pointer()
            .hover(|it| it.bg(lit).text_color(danger))
            .on_click(cx.listener(move |this, _, _, cx| this.remove_row(key, cx)))
            .child(under_pointer())
            .child(text("×"))
            .named("remove-answer");
        // The last one can't go.
        let remove = (self.rows.len() > 1).then_some(remove);
        div()
            .flex()
            .items_start()
            .gap(px(8.))
            .child(emoji)
            .child(words)
            .child(div().flex_none().mt(px(3.)).size(px(32.)).children(remove))
    }

    /// Tab, or another answer, may be at something that's scrolled away.
    fn follow_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = window.focused(cx);
        if now == self.focused {
            return;
        }
        self.focused.clone_from(&now);
        let stop = self.stops.0.iter().find(|(focus, _)| Some(focus) == now.as_ref());
        let Some(place) = stop.map(|(_, place)| place.clone()) else { return };
        let scroll = self.scroll.clone();
        let this = cx.weak_entity();
        // It's known where it is once it was drawn.
        window.on_next_frame(move |_, cx| {
            let (it, seen) = (place.get(), scroll.bounds());
            let under = it.bottom() + px(8.) - seen.bottom();
            let over = seen.top() + px(8.) - it.top();
            let by = if under > px(0.) { -under } else { over.max(px(0.)) };
            if by != px(0.) {
                let mut offset = scroll.offset();
                offset.y = (offset.y + by).clamp(-scroll.max_offset().y, px(0.));
                scroll.set_offset(offset);
                let _ = this.update(cx, |_, cx| cx.notify());
            }
        });
    }
}

impl Render for PollDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_keyboard(window, cx);
        let muted = colour(cx.colours().fg_muted);
        let label = |said: SharedString| {
            div()
                .mt(px(8.))
                .text_size(px(TEXT_SM))
                .line_height(px(TEXT_SM * 1.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(muted)
                .child(text(said))
        };
        let (question, answers) = (trimmed(&self.question, cx), self.answers(cx));
        let is_valid = !question.is_empty() && !answers.is_empty();
        let is_locked = self.poll.is_some();
        let loses = self.poll.as_ref().is_some_and(|poll| poll.loses_votes(&question, &answers));
        let most = MOST_OPTIONS.saturating_sub(if loses { 0 } else { self.added });

        let count = self.rows.len();
        // What's left of rows that are gone.
        self.stops.0.truncate(count + 6);
        let focus = self.question.focus_handle(cx);
        let asked = framed_on_dialog(&self.question, window, cx);
        let asked = self.stops.at(0, &focus, asked).named("question");
        let rows: Vec<_> = (0..count).map(|at| self.row(at, window, cx)).collect();
        let handles = self.handles.clone();
        let add = (count < most).then(|| {
            let add = Button::new("add-row", cx.t("chat.pollDialog.addAnswer"))
                .kind(Kind::Secondary)
                .size(Size::Small)
                .called("add-row")
                .focus(&handles[0])
                .on_press(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.add_row(None, window, cx);
                    if let Some(row) = this.rows.last() {
                        window.focus(&row.words.focus_handle(cx), cx);
                    }
                    cx.notify();
                }));
            let add = div().mt(px(4.)).flex().line_height(px(21.)).child(add);
            self.stops.at(count + 1, &handles[0], add)
        });
        if add.is_none() {
            // Those after it keep their places.
            self.stops.at(count + 1, &handles[0], div());
        }
        let hint = self.warning(&question, &answers).map(|why| {
            div()
                .my(px(4.))
                .text_size(px(13.))
                .line_height(px(19.5))
                .text_color(muted)
                .child(text(cx.t(why)))
                .named("loses")
        });

        let known = DURATIONS.iter().map(|(lasts, _, _)| Some(*lasts));
        // One from before they had an end goes on until it's ended.
        let mut lengths: Vec<Option<i64>> =
            self.lasts.is_none().then_some(None).into_iter().chain(known).collect();
        if !lengths.contains(&self.lasts) {
            lengths.insert(0, self.lasts);
        }
        let named = |lasts: &Option<i64>| {
            let Some(lasts) = lasts else { return cx.t("chat.pollDialog.noEnd") };
            let one = DURATIONS.iter().find(|(it, _, _)| it == lasts);
            one.map_or_else(SharedString::default, |(_, key, many)| cx.t_count(key, *many, &[]))
        };
        let names = lengths.iter().map(named).collect();
        let chosen = lengths.iter().position(|it| *it == self.lasts).unwrap_or(0);
        let this = cx.weak_entity();
        let duration = Select::new(
            "duration",
            cx.t("chat.pollDialog.duration"),
            names,
            chosen,
            &handles[1],
            move |at, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.lasts = lengths[at];
                    cx.notify();
                });
            },
        );
        let duration = div().child(duration.disabled(is_locked));
        let duration = self.stops.at(count + 2, &handles[1], duration).named("duration");

        let toggles =
            [("multi", self.is_multiple), ("open", self.is_open), ("hidden", self.is_hidden)];
        let words = [
            ["chat.pollDialog.multi", "chat.pollDialog.multiHint", "chat.pollDialog.multiLocked"],
            ["chat.pollDialog.open", "chat.pollDialog.openHint", "chat.pollDialog.openLocked"],
            [
                "chat.pollDialog.hidden",
                "chat.pollDialog.hiddenHint",
                "chat.pollDialog.hiddenLocked",
            ],
        ];
        let mut ticked = Vec::new();
        for (at, (id, is_on)) in toggles.into_iter().enumerate() {
            let [title, hint, locked] = words[at];
            let said = [cx.t(title), cx.t(if is_locked { locked } else { hint })];
            let change = cx.listener(move |this: &mut Self, is_on: &bool, _, cx| {
                *[&mut this.is_multiple, &mut this.is_open, &mut this.is_hidden][at] = *is_on;
                cx.notify();
            });
            let toggle =
                Toggle::new(id, is_on, said, &handles[at + 2], move |is_on, window, cx| {
                    change(&is_on, window, cx);
                });
            let toggle = div().mt(px(8.)).mb(px(10.)).child(toggle.disabled(is_locked));
            let toggle = self.stops.at(count + 3 + at, &handles[at + 2], toggle);
            ticked.push(toggle.named(id));
        }

        let form = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .mb(px(12.))
            .child(label(cx.t("chat.pollDialog.question")))
            .child(asked)
            .child(label(cx.t("chat.pollDialog.answers")))
            .child(div().flex().flex_col().gap(px(6.)).children(rows))
            .children(add)
            .children(hint)
            .child(label(cx.t("chat.pollDialog.duration")))
            .child(duration)
            .children(ticked);
        let why = self.trouble.clone().map(|why| trouble(why, cx).mb(px(16.)).into_any_element());
        let inside: Vec<AnyElement> =
            [Some(form.into_any_element()), why].into_iter().flatten().collect();

        let cancel = Button::new("cancel", cx.t("common.cancel"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("cancel")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        let post = cx.t(if is_locked { "common.save" } else { "chat.pollDialog.post" });
        let post = Button::new("post", post)
            .size(Size::Small)
            .called("post")
            .disabled(self.doing.is_some() || !is_valid)
            .on_press(cx.listener(|this, _, _, cx| this.submit(cx)));
        let picker = self.picking.as_ref().and_then(|open| {
            let row = self.rows.iter().find(|row| row.key == open.key)?;
            Some(emoji_picker::beside(row.emoji_button.get(), &open.picker, window))
        });
        div()
            .min_h_0()
            .flex()
            .flex_col()
            .child(body(&self.scroll, inside, window, cx))
            .child(actions(cx).child(cancel).child(post))
            .children(picker)
    }
}
