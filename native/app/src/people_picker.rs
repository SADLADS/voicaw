//! A list of people to tick, that can be searched (`UserPicker.jsx`): for a new group, and adding somebody to one.

use gpui::{
    App, Context, Div, Entity, Pixels, Render, Role, ScrollHandle, SharedString, Size, Stateful,
    Toggled, Window, div, prelude::*, px, size,
};
use voicaw_client::chat::Person;
use voicaw_client::editor::Field;

use crate::avatar::avatar;
use crate::button::own_focus;
use crate::form::{field, framed_on_dialog, tick};
use crate::home::Home;
use crate::look::Looks;
use crate::message_box::MessageBox;
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{colour, text};

const PICTURE: f32 = 30.;
/// How high the list gets, and how much of the window it may take.
const HIGHEST: f32 = 340.;
const OF_WINDOW: f32 = 0.45;
/// Between a field's text and its line.
pub const PADDING: Size<Pixels> = size(px(12.), px(6.));

pub struct PeoplePicker {
    home: Entity<Home>,
    /// Friends, but none of those who are `there` already.
    people: Vec<Person>,
    there: Vec<i64>,
    chosen: Vec<i64>,
    /// How many can be.
    most: usize,
    search: Entity<MessageBox>,
    scroll: ScrollHandle,
}

impl PeoplePicker {
    /// `there`: who isn't offered. `most`: how many can be ticked.
    pub fn new(
        home: Entity<Home>,
        there: Vec<i64>,
        most: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = field(Field::Line, cx.t("groups.userPicker.search"), None, window, cx);
        search.update(cx, |search, _| search.set_padding(PADDING));
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        cx.observe(&home, |this, _, cx| this.look(cx)).detach();
        let scroll = ScrollHandle::new();
        let mut this =
            Self { home, people: Vec::new(), there, chosen: Vec::new(), most, search, scroll };
        this.look(cx);
        this
    }

    /// Whoever's a friend may only be known now, or not be one any more.
    fn look(&mut self, cx: &mut Context<Self>) {
        let directory = self.home.read(cx).directory();
        let friends = &directory.friends().friends;
        let is_offered = |one: &&Person| {
            friends.contains(&one.id) && one.deleted_at.is_none() && !self.there.contains(&one.id)
        };
        self.people = directory.people().iter().filter(is_offered).cloned().collect();
        self.chosen.retain(|one| self.people.iter().any(|person| person.id == *one));
        drop(directory);
        cx.notify();
    }

    /// Whoever's ticked, as they're listed.
    pub fn chosen(&self) -> impl Iterator<Item = &Person> {
        self.people.iter().filter(|one| self.chosen.contains(&one.id))
    }

    fn toggle(&mut self, person: i64, cx: &mut Context<Self>) {
        if let Some(at) = self.chosen.iter().position(|one| *one == person) {
            self.chosen.remove(at);
        } else if self.chosen.len() < self.most {
            self.chosen.push(person);
        }
        cx.notify();
    }

    fn row(&self, person: i64, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let store = Sessions::of(cx).read(cx).config().s3_endpoint.clone();
        let home = self.home.read(cx);
        let directory = home.directory();
        let name: SharedString = directory.name(person).to_owned().into();
        let username = directory.profile(person).map(|it| it.username.clone());
        let face = home.picture(person, px(PICTURE), &store);
        let face = avatar(person, username.unwrap_or_default(), face, px(PICTURE));
        drop(directory);
        let is_chosen = self.chosen.contains(&person);
        let is_full = !is_chosen && self.chosen.len() >= self.most;
        let id: SharedString = format!("pick {person}").into();
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(!is_full);
        let under = colour(cx.colours().bg_hover);
        let tick = div().flex_none().child(tick(is_chosen, 18., &focus, window, cx));
        div()
            .id(id)
            .named_as(|| format!("pick {name}"))
            .role(Role::CheckBox)
            .aria_label(name.clone())
            .aria_toggled(if is_chosen { Toggled::True } else { Toggled::False })
            .track_focus(&focus)
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(6.))
            .cursor_pointer()
            .when(is_chosen, |it| it.bg(under))
            .hover(move |it| it.bg(under))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(person, cx)))
            .child(div().flex_none().child(face))
            .child(div().flex_1().min_w_0().truncate().child(text(name)))
            .child(tick.when(is_full, |it| it.opacity(0.5)))
    }
}

impl Render for PeoplePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wanted = self.search.read(cx).editor().text().trim().to_lowercase();
        let directory = self.home.read(cx).directory();
        let is_wanted = |one: &i64| wanted.is_empty() || directory.is_called(*one, &wanted);
        let shown: Vec<_> = self.people.iter().map(|one| one.id).filter(is_wanted).collect();
        drop(directory);
        let empty = shown.is_empty().then(|| {
            let empty = div().p(px(8.)).text_color(colour(cx.colours().fg_muted));
            empty.child(text(cx.t("groups.userPicker.empty")))
        });
        let rows: Vec<_> = shown.into_iter().map(|one| self.row(one, window, cx)).collect();
        let rows = div().id("people").role(Role::List).children(rows).children(empty);
        let highest = px(HIGHEST).min(window.viewport_size().height * OF_WINDOW);
        let search = framed_on_dialog(&self.search, window, cx).named("search-people");
        let list = scrolls("people-to-pick", &self.scroll, Bar::Page, rows, window, cx);
        div().flex().flex_col().gap(px(8.)).child(search).child(list.max_h(highest))
    }
}

/// How many are ticked in one.
pub fn chosen_in(picker: &Entity<PeoplePicker>, cx: &App) -> Vec<Person> {
    picker.read(cx).chosen().cloned().collect()
}
