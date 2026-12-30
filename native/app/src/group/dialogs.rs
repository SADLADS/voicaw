//! Making a group (`NewGroupDialog.jsx`), and changing one (`GroupMembers.jsx`).

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, prelude::*};
use voicaw_client::chat::Group;
use voicaw_client::editor::Field;
use voicaw_client::encryption::{MAX_MEMBERS, MAX_NAME};
use voicaw_client::pages::Route;

use crate::dialog::{Question, ask};
use crate::form::framed_on_dialog;
use crate::form_dialog::{Form, FormDialog, fill_in, hint};
use crate::home::Home;
use crate::look::Looks;
use crate::menu::Picked;
use crate::message_box::MessageBox;
use crate::named::Named;
use crate::pages::go;
use crate::people_picker::{PADDING, PeoplePicker, chosen_in};

fn name_field(
    label: &'static str,
    says: &'static str,
    name: &str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<MessageBox> {
    let (label, says) = (cx.t(label), cx.t(says));
    cx.new(|cx| {
        let most = Some(MAX_NAME);
        let mut field = MessageBox::field(Field::Line, name, most, label, says, window, cx);
        field.set_padding(PADDING);
        field
    })
}

fn named(field: &Entity<MessageBox>, window: &mut Window, cx: &mut App) -> AnyElement {
    framed_on_dialog(field, window, cx).named("group-name").into_any_element()
}

struct NewGroup {
    name: Entity<MessageBox>,
    people: Entity<PeoplePicker>,
}

impl Form for NewGroup {
    fn button(&self, is_busy: bool, cx: &App) -> SharedString {
        cx.t(if is_busy { "groups.newGroup.creating" } else { "groups.newGroup.create" })
    }

    fn is_ready(&self, cx: &App) -> bool {
        self.people.read(cx).chosen().count() >= 2
    }

    fn parts(
        &self,
        _: bool,
        window: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> Vec<AnyElement> {
        let says = cx.t_with("groups.newGroup.hint", &[("max", &(MAX_MEMBERS - 1))]);
        let name = named(&self.name, window, cx);
        vec![hint(says, cx), name, self.people.clone().into_any_element()]
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let others = chosen_in(&self.people, cx);
        let name = self.name.read(cx).editor().text().to_owned();
        let open = |id, cx: &mut App| go(Route::Group(id), cx);
        Home::change_chats(async move |chats| chats.new_group(others, &name).await, open, cx)
    }
}

pub fn new_group(window: &mut Window, cx: &mut App) {
    let Some(home) = Home::of(cx) else { return };
    let title = cx.t("groups.newGroup.title");
    let make = |window: &mut Window, cx: &mut Context<FormDialog<NewGroup>>| {
        let label = "groups.newGroup.nameLabel";
        let name = name_field(label, "groups.newGroup.namePlaceholder", "", window, cx);
        let people = cx.new(|cx| PeoplePicker::new(home, Vec::new(), MAX_MEMBERS - 1, window, cx));
        cx.observe(&people, |_, _, cx| cx.notify()).detach();
        NewGroup { name, people }
    };
    fill_in(title, make, window, cx);
}

struct Adding {
    group: String,
    people: Entity<PeoplePicker>,
}

impl Form for Adding {
    fn button(&self, is_busy: bool, cx: &App) -> SharedString {
        cx.t(if is_busy { "groups.members.adding" } else { "common.add" })
    }

    fn is_ready(&self, cx: &App) -> bool {
        self.people.read(cx).chosen().next().is_some()
    }

    fn parts(
        &self,
        _: bool,
        _: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> Vec<AnyElement> {
        vec![hint(cx.t("groups.members.addHint"), cx), self.people.clone().into_any_element()]
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let (group, people) = (self.group.clone(), chosen_in(&self.people, cx));
        let add = async move |chats: voicaw_client::chat::Chats| {
            for person in people {
                chats.add_to_group(&group, person).await?;
            }
            Ok(())
        };
        Home::change_chats(add, |(), _| {}, cx)
    }
}

pub fn add_people(home: Entity<Home>, group: &Group, window: &mut Window, cx: &mut App) {
    let (id, there) = (group.id.clone(), group.members().collect::<Vec<_>>());
    let title = cx.t("groups.members.addTitle");
    let make = |window: &mut Window, cx: &mut Context<FormDialog<Adding>>| {
        let room = MAX_MEMBERS.saturating_sub(there.len());
        let people = cx.new(|cx| PeoplePicker::new(home, there, room, window, cx));
        cx.observe(&people, |_, _, cx| cx.notify()).detach();
        Adding { group: id, people }
    };
    fill_in(title, make, window, cx);
}

struct Naming {
    group: String,
    name: Entity<MessageBox>,
}

impl Form for Naming {
    fn button(&self, _: bool, cx: &App) -> SharedString {
        cx.t("common.save")
    }

    fn is_ready(&self, _: &App) -> bool {
        true
    }

    fn parts(
        &self,
        _: bool,
        window: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> Vec<AnyElement> {
        vec![named(&self.name, window, cx), hint(cx.t("groups.members.nameHint"), cx)]
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let (group, name) = (self.group.clone(), self.name.read(cx).editor().text().to_owned());
        let rename =
            async move |chats: voicaw_client::chat::Chats| chats.rename_group(&group, &name).await;
        Home::change_chats(rename, |(), _| {}, cx)
    }
}

pub fn rename(group: &Group, window: &mut Window, cx: &mut App) {
    let title = cx.t("groups.members.renameTitle");
    let make = |window: &mut Window, cx: &mut Context<FormDialog<Naming>>| {
        let (label, says) = ("groups.members.nameLabel", "groups.members.namePlaceholder");
        let name = name_field(label, says, group.name().unwrap_or_default(), window, cx);
        Naming { group: group.id.clone(), name }
    };
    fill_in(title, make, window, cx);
}

pub fn ask_to_remove(
    group: String,
    person: i64,
    name: SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    let name: &voicaw_client::i18n::Values = &[("name", &name)];
    let question = Question::new(
        cx.t_with("groups.members.removeName", name),
        cx.t_with("groups.members.removeMessage", name),
        cx.t("common.remove"),
    );
    let does = move |_: &mut Window, cx: &mut App| {
        let group = group.clone();
        let remove = async move |chats: voicaw_client::chat::Chats| {
            chats.remove_from_group(&group, person).await
        };
        Home::change_chats(remove, |(), _| {}, cx)
    };
    ask(question, does, window, cx);
}

pub fn ask_to_leave(home: Entity<Home>, group: &Group, window: &mut Window, cx: &mut App) {
    let is_owner = group.owner() == Some(home.read(cx).directory().me());
    let message =
        if is_owner { "groups.members.leaveOwnerMessage" } else { "groups.members.leaveMessage" };
    let title = cx.t("groups.members.leave");
    let question = Question::new(title, cx.t(message), cx.t("groups.members.leaveConfirm"));
    let group = group.id.clone();
    let does = move |_: &mut Window, cx: &mut App| {
        let (id, left, home) = (group.clone(), group.clone(), home.clone());
        Home::change_chats(
            async move |chats| chats.leave_group(&id).await,
            move |(), cx| home.update(cx, |home, cx| home.left(&left, cx)),
            cx,
        )
    };
    ask(question, does, window, cx);
}
