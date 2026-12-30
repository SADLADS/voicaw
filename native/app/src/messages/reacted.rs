//! Who reacted to a message with what (`ReactionsDialog.jsx`): a tab for each emoji, and those who did.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle, Focusable,
    Render, Role, ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px, relative,
};
use voicaw_client::chat::{Reacted, reacted};

use super::open::OpenChat;
use super::reactions::{called, name_of, picture};
use crate::avatar::avatar;
use crate::button::{own_focus, ring};
use crate::dialog::{self, Dialog, body};
use crate::known::Known;
use crate::look::Looks;
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::ui::{colour, text, tip};

struct Reactions {
    chat: Entity<OpenChat>,
    message: i64,
    known: Rc<dyn Known>,
    all: Vec<Reacted>,
    /// Which one's shown: the first if it's gone.
    chosen: Option<Arc<str>>,
    scrolls: [ScrollHandle; 3],
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for Reactions {}

impl Focusable for Reactions {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Opens them over the page, `chosen` first.
pub fn show_reactions(
    chat: Entity<OpenChat>,
    message: i64,
    known: Rc<dyn Known>,
    chosen: Option<Arc<str>>,
    window: &mut Window,
    cx: &mut App,
) {
    let of = move |chat: &Entity<OpenChat>, cx: &App| {
        let message = chat.read(cx).timeline().find(message);
        message.map(|message| reacted(&message.reactions)).unwrap_or_default()
    };
    let all = of(&chat, cx);
    if all.is_empty() {
        return;
    }
    let reactions = cx.new(|cx| {
        cx.observe(&chat, move |this: &mut Reactions, chat, cx| {
            let all = of(&chat, cx);
            if all.is_empty() {
                cx.emit(DismissEvent);
            } else if this.all != all {
                this.all = all;
                cx.notify();
            }
        })
        .detach();
        let (scrolls, focus) = (<[ScrollHandle; 3]>::default(), cx.focus_handle());
        Reactions { chat, message, known, all, chosen, scrolls, focus }
    });
    let title = cx.t("chat.reactions.dialogTitle");
    let dialog = cx.new(|cx| Dialog::new(title, reactions, cx).width(560.));
    dialog::open(dialog, window, cx);
}

/// One of the tabs, without what's on it.
pub(super) fn tab(
    index: usize,
    is_chosen: bool,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus(("tab", index).into(), window, cx).tab_stop(true);
    let colours = cx.colours();
    let (lit, front) = (colour(colours.bg_elevated_hover), colour(colours.fg));
    div()
        .id(("tab", index))
        .role(Role::Tab)
        .aria_selected(is_chosen)
        .track_focus(&focus)
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .p(px(8.))
        .rounded(px(4.))
        .text_size(px(14.))
        .line_height(px(21.))
        .cursor_pointer()
        .map(|it| match is_chosen {
            true => it.bg(colour(colours.bg_hover)).text_color(front),
            false => {
                it.text_color(colour(colours.fg_muted)).hover(|it| it.bg(lit).text_color(front))
            }
        })
        .children(ring(&focus, 4., 0., window, cx))
}

/// Somebody with their picture, and what's at the end of their line.
pub(super) fn person(
    person: i64,
    known: &dyn Known,
    more: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let id = person.to_string();
    let mut name: SharedString = name_of(person, known, cx).into();
    let username = known.username(&id).unwrap_or_else(|| name.to_string());
    if known.is_me(&id) {
        name = cx.t_with("chat.pollVoters.you", &[("name", &name)]);
    }
    div()
        .id(("person", person as usize))
        .role(Role::ListItem)
        .flex()
        .items_center()
        .gap(px(10.))
        .py(px(6.))
        .child(avatar(person, username, known.picture(&id), px(32.)))
        .child(div().flex_1().min_w_0().child(text(name)))
        .children(more)
        .into_any_element()
}

/// The tabs, and beside them the people of the chosen one. `wide`: the tabs, if not by how wide it all is. `labels`: theirs.
pub(super) fn panes(
    [all, left, right]: &[ScrollHandle; 3],
    wide: Option<f32>,
    [tabs_label, people_label]: [SharedString; 2],
    (tabs, people): (Vec<AnyElement>, Vec<AnyElement>),
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let highest = window.viewport_size().height * 0.6;
    let tabs = div().id("tabs-inside").flex().flex_col().gap(px(2.)).children(tabs);
    let tabs = tabs.role(Role::TabList).aria_label(tabs_label);
    let tabs = scrolls("tabs", left, Bar::Page, tabs, window, cx);
    let people = div().id("people-inside").pl(px(12.)).children(people);
    let people = people.role(Role::TabPanel).aria_label(people_label);
    let people = scrolls("people", right, Bar::Page, people, window, cx);
    let edge = colour(cx.colours().border_dark);
    let beside = div().flex_none().flex().flex_col().child(tabs);
    let beside = match wide {
        Some(wide) => beside.w(px(wide)),
        None => beside.w(relative(0.42)),
    };
    let people =
        div().flex_1().min_w_0().flex().flex_col().border_l_1().border_color(edge).child(people);
    let inside = div()
        .flex()
        .gap(px(12.))
        .min_h(px(240.).min(highest))
        .max_h(highest)
        .child(beside)
        .child(people);
    div().min_h_0().flex().flex_col().child(body(all, [inside.into_any_element()], window, cx))
}

impl Reactions {
    fn tab(
        &self,
        index: usize,
        of: &Reacted,
        is_chosen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (name, count) = (called(&of.emoji), of.by.len());
        let label = cx.t_count("chat.reactions.tabLabel", count as u64, &[("emoji", &name)]);
        let emoji = of.emoji.clone();
        tab(index, is_chosen, window, cx)
            .aria_label(label)
            .tooltip(tip(name))
            .justify_between()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.chosen = Some(emoji.clone());
                this.scrolls[2].set_offset(gpui::Point::default());
                cx.notify();
            }))
            .child(picture(&of.emoji, px(22.), &*self.known))
            .child(text(count.to_string()))
            .named("tab")
            .into_any_element()
    }

    fn person(
        &self,
        person: i64,
        emoji: &Arc<str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = colour(cx.colours().fg_muted);
        let danger = colour(cx.colours().danger);
        let can_take = self.known.is_me(&person.to_string()) && !self.chat.read(cx).is_kept();
        let take = can_take.then(|| {
            let (emoji, label) = (emoji.clone(), cx.t("chat.reactions.remove"));
            let focus = own_focus("take-back".into(), window, cx).tab_stop(true);
            div()
                .id("take-back")
                .role(Role::Button)
                .aria_label(label.clone())
                .tooltip(tip(label))
                .track_focus(&focus)
                .relative()
                .flex_none()
                .px(px(6.))
                .text_size(px(20.))
                .line_height(px(20.))
                .text_color(muted)
                .hover(|it| it.text_color(danger))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let message = this.message;
                    this.chat.update(cx, |chat, cx| chat.react(message, &emoji, cx));
                }))
                .child(text("×"))
                .children(ring(&focus, 4., 0., window, cx))
                .named("take-back")
        });
        self::person(person, &*self.known, take.map(IntoElement::into_any_element), cx)
    }
}

impl Render for Reactions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_chosen = |one: &Reacted| Some(&one.emoji) == self.chosen.as_ref();
        let chosen = self.all.iter().position(is_chosen).unwrap_or(0);
        let tabs = self.all.iter().enumerate();
        let tabs: Vec<_> =
            tabs.map(|(at, one)| self.tab(at, one, at == chosen, window, cx)).collect();
        // It closes once there's none.
        let shown = self.all.get(chosen).cloned();
        let label = shown
            .as_ref()
            .map(|it| cx.t_with("chat.reactions.reactedWith", &[("emoji", &called(&it.emoji))]));
        let people = shown.iter().flat_map(|it| it.by.iter().map(move |id| (*id, &it.emoji)));
        let people: Vec<_> = people.map(|(id, emoji)| self.person(id, emoji, window, cx)).collect();
        let labels = [cx.t("chat.reactions.dialogTitle"), label.unwrap_or_default()];
        panes(&self.scrolls, Some(110.), labels, (tabs, people), window, cx)
            .track_focus(&self.focus)
    }
}
