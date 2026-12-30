//! Who voted for what in a poll (`PollVoters.jsx`): a tab for each answer, and those who chose it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, Render,
    ScrollHandle, Window, div, prelude::*, px,
};
use voicaw_client::chat::{Poll, Tally};

use super::open::OpenChat;
use super::reacted::{panes, person, tab};
use super::reactions::picture;
use crate::dialog::{self, Dialog};
use crate::known::Known;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, text};

struct Voters {
    known: Rc<dyn Known>,
    /// With the answers people added.
    poll: Poll,
    tally: Tally,
    /// Whose are shown: the first one's if it's gone.
    chosen: String,
    scrolls: [ScrollHandle; 3],
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for Voters {}

impl Focusable for Voters {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn counted(chat: &Entity<OpenChat>, message: i64, cx: &App) -> Option<(Poll, Tally)> {
    let message = chat.read(cx).timeline().find(message)?;
    let poll = Poll::read(message.body.text()?)?;
    let ends_at = poll.ends_at(Some(message.at));
    let poll = poll.with_added(&message.reactions, message.by, ends_at);
    let tally = poll.tally(&message.reactions, ends_at);
    Some((poll, tally))
}

/// Opens them over the page, those of `chosen` first.
pub fn show_voters(
    chat: &Entity<OpenChat>,
    message: i64,
    known: Rc<dyn Known>,
    chosen: String,
    window: &mut Window,
    cx: &mut App,
) {
    let Some((poll, tally)) = counted(chat, message, cx) else { return };
    let title = poll.question.clone();
    let voters = cx.new(|cx| {
        cx.observe(chat, move |this: &mut Voters, chat, cx| {
            // It was deleted.
            let Some((poll, tally)) = counted(&chat, message, cx) else {
                return cx.emit(DismissEvent);
            };
            if (&poll, &tally) != (&this.poll, &this.tally) {
                (this.poll, this.tally) = (poll, tally);
                cx.notify();
            }
        })
        .detach();
        let (scrolls, focus) = (<[ScrollHandle; 3]>::default(), cx.focus_handle());
        Voters { known, poll, tally, chosen, scrolls, focus }
    });
    let dialog = cx.new(|cx| Dialog::new(title, voters, cx).width(560.));
    dialog::open(dialog, window, cx);
}

impl Voters {
    fn tab(
        &self,
        at: usize,
        is_chosen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let option = &self.poll.options[at];
        let count = format!("({})", self.tally.voters[at].len());
        let emoji = option.emoji.as_deref();
        let emoji = emoji.map(|one| div().flex_none().child(picture(one, px(20.), &*self.known)));
        let id = option.id.clone();
        tab(at, is_chosen, window, cx)
            .aria_label(format!("{} {count}", option.text))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.chosen.clone_from(&id);
                this.scrolls[2].set_offset(gpui::Point::default());
                cx.notify();
            }))
            .children(emoji)
            .child(div().flex_1().min_w_0().child(text(option.text.clone())))
            .child(div().flex_none().child(text(count)))
            .named("tab")
            .into_any_element()
    }
}

impl Render for Voters {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.poll.options.iter().position(|one| one.id == self.chosen).unwrap_or(0);
        let all = 0..self.poll.options.len();
        let tabs: Vec<_> = all.map(|at| self.tab(at, at == chosen, window, cx)).collect();
        let voters = &self.tally.voters[chosen];
        let people = if voters.is_empty() {
            let none = div()
                .my(px(4.))
                .text_size(px(13.))
                .line_height(px(19.5))
                .text_color(colour(cx.colours().fg_muted))
                .child(text(cx.t("chat.pollVoters.none")));
            vec![none.into_any_element()]
        } else {
            let one = |id: &i64| person(*id, &*self.known, None, cx);
            voters.iter().map(one).collect()
        };
        let answer = &self.poll.options[chosen].text;
        let labels = [
            cx.t("chat.pollDialog.answers"),
            cx.t_with("chat.pollVoters.votedFor", &[("answer", answer)]),
        ];
        panes(&self.scrolls, None, labels, (tabs, people), window, cx).track_focus(&self.focus)
    }
}
