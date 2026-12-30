//! Who reacted to a message with what (`ReactionsDialog.jsx`): a tab for each emoji, and those who did.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, Render,
    Role, ScrollHandle, SharedString, Window, div, prelude::*, px,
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

impl Reactions {
    fn tab(
        &self,
        index: usize,
        of: &Reacted,
        is_chosen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colours = cx.colours();
        let (name, count) = (called(&of.emoji), of.by.len());
        let label = cx.t_count("chat.reactions.tabLabel", count as u64, &[("emoji", &name)]);
        let focus = own_focus(("tab", index).into(), window, cx).tab_stop(true);
        let emoji = of.emoji.clone();
        let (lit, front) = (colour(colours.bg_elevated_hover), colour(colours.fg));
        div()
            .id(("tab", index))
            .role(Role::Tab)
            .aria_selected(is_chosen)
            .aria_label(label)
            .tooltip(tip(name))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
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
            .on_click(cx.listener(move |this, _, _, cx| {
                this.chosen = Some(emoji.clone());
                this.scrolls[2].set_offset(gpui::Point::default());
                cx.notify();
            }))
            .child(picture(&of.emoji, px(22.), &*self.known))
            .child(text(count.to_string()))
            .children(ring(&focus, 4., 0., window, cx))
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
        let colours = cx.colours();
        let id = person.to_string();
        let is_me = self.known.is_me(&id);
        let mut name: SharedString = name_of(person, &*self.known, cx).into();
        let username = self.known.username(&id).unwrap_or_else(|| name.to_string());
        if is_me {
            name = cx.t_with("chat.pollVoters.you", &[("name", &name)]);
        }
        let can_take = is_me && !self.chat.read(cx).is_kept();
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
                .text_color(colour(colours.fg_muted))
                .hover(|it| it.text_color(colour(colours.danger)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let message = this.message;
                    this.chat.update(cx, |chat, cx| chat.react(message, &emoji, cx));
                }))
                .child(text("×"))
                .children(ring(&focus, 4., 0., window, cx))
                .named("take-back")
        });
        div()
            .id(("person", person as usize))
            .role(Role::ListItem)
            .flex()
            .items_center()
            .gap(px(10.))
            .py(px(6.))
            .child(avatar(person, username, self.known.picture(&id), px(32.)))
            .child(div().flex_1().min_w_0().child(text(name)))
            .children(take)
            .into_any_element()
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
        let highest = window.viewport_size().height * 0.6;
        let [all, left, right] = &self.scrolls;
        let tabs = div().id("tabs-inside").flex().flex_col().gap(px(2.)).children(tabs);
        let tabs = tabs.role(Role::TabList).aria_label(cx.t("chat.reactions.dialogTitle"));
        let tabs = scrolls("tabs", left, Bar::Page, tabs, window, cx);
        let people = div().id("people-inside").pl(px(12.)).children(people);
        let people = people.role(Role::TabPanel).aria_label(label.unwrap_or_default());
        let people = scrolls("people", right, Bar::Page, people, window, cx);
        let edge = colour(cx.colours().border_dark);
        let inside = div()
            .flex()
            .gap(px(12.))
            .min_h(px(240.).min(highest))
            .max_h(highest)
            .child(div().flex_none().w(px(110.)).flex().flex_col().child(tabs))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .border_l_1()
                    .border_color(edge)
                    .child(people),
            );
        div().min_h_0().flex().flex_col().track_focus(&self.focus).child(body(
            all,
            [inside.into_any_element()],
            window,
            cx,
        ))
    }
}
