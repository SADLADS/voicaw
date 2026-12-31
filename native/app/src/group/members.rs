//! Who's in a group, beside its chat, and what can be done with it (`GroupMembers.jsx`).

use std::sync::Arc;

use gpui::{
    Context, Div, Entity, FontWeight, MouseButton, Render, Role, ScrollHandle, SharedString,
    Stateful, Window, div, prelude::*, px,
};
use voicaw_client::chat::Group;
use voicaw_client::encryption::MAX_MEMBERS;

use super::dialogs::{add_people, ask_to_leave, ask_to_remove, rename};
use super::picture::change_picture;
use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{own_focus, ring};
use crate::card::{Opened, Place};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::person_menu::show_menu;
use crate::presence::{
    Behind, Mark, Signed, changing_sign_in_line, sign_in_line, sign_of, status_words, with_sign,
};
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{TEXT, colour, placed, text, tip};

const WIDTH: f32 = 240.;
const PICTURE: f32 = 32.;
const SMALL: f32 = 12.;

pub struct MemberList {
    home: Entity<Home>,
    group: Arc<Group>,
    scroll: ScrollHandle,
    opened: Opened,
    at: Place,
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Add,
    Rename,
    Picture,
    Leave,
}

impl MemberList {
    pub fn new(home: Entity<Home>, group: Arc<Group>, cx: &mut Context<Self>) -> Self {
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        Self {
            home,
            group,
            scroll: ScrollHandle::new(),
            opened: Opened::default(),
            at: Place::default(),
        }
    }

    pub fn set(&mut self, group: Arc<Group>, cx: &mut Context<Self>) {
        if !Arc::ptr_eq(&self.group, &group) {
            self.group = group;
            cx.notify();
        }
    }

    fn member(&self, person: i64, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let store = Sessions::of(cx).read(cx).config().s3_endpoint.clone();
        let home = self.home.read(cx);
        let directory = home.directory();
        let me = directory.me();
        let name: SharedString = match directory.name(person) {
            "" => cx.t("groups.members.someone"),
            name => name.to_owned().into(),
        };
        let username = directory.profile(person).map(|it| it.username.clone());
        let status = directory.status(person);
        let face = home.picture(person, px(PICTURE), &store);
        let face = avatar(person, username.unwrap_or_default(), face, px(PICTURE));
        drop(directory);
        let group: SharedString = format!("member {person}").into();
        let base = colour(colours.bg_base);
        let under = colour(colours.bg_hover);
        let how = Signed {
            side: PICTURE,
            mark: Mark::Small,
            sign: sign_of(status, colours),
            opacity: 1.,
            behind: Behind { shade: base, under: Some((group.clone(), base.blend(under))) },
        };
        let words = {
            let home = self.home.clone();
            move |cx: &mut gpui::App| {
                let directory = home.read(cx).directory();
                let (status, last) = (directory.status(person), directory.last_online(person));
                drop(directory);
                status_words(status, last, cx)
            }
        };
        let face = div().flex_none().child(with_sign(face, how, words, cx));
        let called = match person == me {
            true => cx.t_with("groups.members.you", &[("name", &name)]),
            false => name.clone(),
        };
        let crown = (self.group.owner() == Some(person)).then(|| {
            let says = cx.t("groups.members.owner");
            div()
                .id("owner")
                .flex_none()
                .role(Role::Image)
                .aria_label(says.clone())
                .tooltip(tip(says))
                .child(sign_in_line(icon::CROWN, SMALL, colour(colours.action_text)))
        });
        let can_remove = self.group.owner() == Some(me) && person != me;
        let remove = can_remove.then(|| self.remove(person, name.clone(), window, cx));
        let home = self.home.clone();
        let is_open = self.opened.is(person);
        let place = if is_open { self.opened.at().clone() } else { Place::default() };
        let at = placed(&place);
        let focus = own_focus(format!("card of {person}").into(), window, cx).tab_stop(true);
        let opens = div()
            .id("opens")
            .role(Role::Button)
            .aria_label(called.clone())
            .aria_expanded(is_open)
            .track_focus(&focus)
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                let left = this.at.get().left();
                this.opened.press((person, None), place.get(), left, window, cx);
            }))
            .child(at)
            .child(face)
            .child(div().flex_1().min_w_0().truncate().child(text(called.clone())))
            .children(crown)
            .children(ring(&focus, 4., 0., window, cx));
        div()
            .id(group.clone())
            .named_as(|| format!("member {name}"))
            .group(group)
            .role(Role::ListItem)
            .aria_label(called)
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(4.))
            .py(px(5.))
            .rounded(px(4.))
            .when(is_open, |it| it.bg(under))
            .hover(move |it| it.bg(under))
            .on_mouse_down(MouseButton::Right, move |press, window, cx| {
                show_menu(&home, person, None, press.position, window, cx);
            })
            .child(opens)
            .children(remove)
    }

    fn remove(
        &self,
        person: i64,
        name: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id: SharedString = format!("remove {person}").into();
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
        let (front, under) = (colour(cx.colours().fg_muted), colour(cx.colours().fg));
        let sign = changing_sign_in_line(icon::USER_MINUS, SMALL, |it| {
            it.text_color(front).group_hover(id.clone(), move |it| it.text_color(under))
        });
        let group = self.group.id.clone();
        div()
            .id(id.clone())
            .named_as(|| format!("remove {name}"))
            .group(id.clone())
            .role(Role::Button)
            .aria_label(cx.t_with("groups.members.removeName", &[("name", &name)]))
            .tooltip(tip(cx.t("groups.members.removeFromGroup")))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(22.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(move |_, window, cx| {
                ask_to_remove(group.clone(), person, name.clone(), window, cx);
            })
            .child(sign)
            .children(ring(&focus, 3., 0., window, cx))
    }

    fn act(&self, action: Action, window: &mut Window, cx: &mut gpui::App) {
        let home = self.home.clone();
        match action {
            Action::Add => add_people(home, &self.group, window, cx),
            Action::Rename => rename(&self.group, window, cx),
            Action::Picture => change_picture(&home, &self.group, window, cx),
            Action::Leave => ask_to_leave(home, &self.group, window, cx),
        }
    }

    fn action(&self, action: Action, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let (id, key, path) = match action {
            Action::Add => ("add-people", "groups.members.addPeople", icon::USER_PLUS),
            Action::Rename => ("rename-group", "groups.members.rename", icon::PEN),
            Action::Picture => ("change-picture", "groups.members.changePicture", icon::IMAGE),
            Action::Leave => ("leave-group", "groups.members.leave", icon::RIGHT_FROM_BRACKET),
        };
        let label = cx.t(key);
        let is_full = matches!(action, Action::Add) && self.group.members().count() >= MAX_MEMBERS;
        let is_danger = matches!(action, Action::Leave);
        let focus = own_focus(id.into(), window, cx).tab_stop(!is_full);
        let front = colour(if is_danger { colours.danger_text } else { colours.fg_muted });
        let under = if is_danger { front } else { colour(colours.fg) };
        let behind = colour(colours.bg_hover);
        let sign = changing_sign_in_line(path, TEXT, |it| {
            let it = it.text_color(front);
            it.when(!is_full, |it| it.group_hover(id, move |it| it.text_color(under)))
        });
        div()
            .id(id)
            .named(id)
            .group(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(6.))
            .py(px(7.))
            .rounded(px(4.))
            .text_color(front)
            .map(|it| match is_full {
                true => it.opacity(0.5),
                false => it
                    .hover(move |it| it.bg(behind).text_color(under))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.act(action, window, cx))),
            })
            .child(sign)
            .child(text(label))
            .children(ring(&focus, 4., 0., window, cx))
    }
}

impl Render for MemberList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let members: Vec<_> = self.group.members().collect();
        let count = cx.t_count("groups.members.header", members.len() as u64, &[]);
        let count = div()
            .pt(px(4.))
            .px(px(4.))
            .pb(px(8.))
            .text_size(px(SMALL))
            .font_weight(FontWeight::BOLD)
            .text_color(colour(colours.fg_muted))
            .child(text(count));
        let members: Vec<_> =
            members.into_iter().map(|person| self.member(person, window, cx)).collect();
        let label = cx.t("common.members");
        let members = div().id("members").role(Role::List).aria_label(label).children(members);
        let actions = [Action::Add, Action::Rename, Action::Picture, Action::Leave];
        let actions = actions.map(|action| self.action(action, window, cx));
        let line = colour(colours.border_dark);
        let actions = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .mt(px(12.))
            .pt(px(10.))
            .border_t_1()
            .border_color(line)
            .children(actions);
        let inside = div().id("inside").size_full().child(
            div().pt(px(8.)).px(px(8.)).pb(px(16.)).child(count).child(members).child(actions),
        );
        let all = scrolls("group-members", &self.scroll, Bar::Page, inside, window, cx);
        div()
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .border_l_1()
            .border_color(line)
            .bg(colour(colours.bg_base))
            .relative()
            .child(placed(&self.at))
            .child(all.size_full().named("group-members"))
    }
}
