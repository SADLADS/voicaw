//! Starting a thread in a channel, from a message or by itself, and renaming one (`ThreadDialog.jsx`).

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, SharedString, Window, div,
    prelude::*, px,
};
use voicaw_client::chat::{Message, thread_name};
use voicaw_client::editor::Field;
use voicaw_client::guilds::{LONGEST_THREAD_NAME, Thread, create_thread, rename_thread};

use super::open;
use crate::form::framed_on_dialog;
use crate::form_dialog::{Form, FormDialog, fill_in, hint};
use crate::guild_dialogs::label;
use crate::home::Home;
use crate::look::Looks;
use crate::menu::Picked;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;

#[derive(Clone)]
enum What {
    /// In this guild's channel, which is called that, from this message.
    Start {
        guild: i64,
        channel: i64,
        channel_name: String,
        message: Option<i64>,
    },
    Rename(i64),
}

struct ThreadName {
    what: What,
    name: Entity<MessageBox>,
}

impl ThreadName {
    fn typed(&self, cx: &App) -> String {
        self.name.read(cx).editor().text().trim().to_owned()
    }
}

impl Form for ThreadName {
    fn button(&self, _: bool, cx: &App) -> SharedString {
        match self.what {
            What::Start { .. } => cx.t("guilds.threads.create"),
            What::Rename(_) => cx.t("common.save"),
        }
    }

    fn is_ready(&self, cx: &App) -> bool {
        !self.typed(cx).is_empty()
    }

    fn first(&self, cx: &App) -> Option<FocusHandle> {
        Some(self.name.focus_handle(cx))
    }

    fn parts(
        &self,
        _: bool,
        window: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> Vec<AnyElement> {
        let about = match &self.what {
            What::Start { channel_name, message, .. } => {
                let says = match message {
                    Some(_) => "guilds.threads.dialogHintMessage",
                    None => "guilds.threads.dialogHint",
                };
                Some(hint(cx.t_with(says, &[("name", channel_name)]), cx))
            }
            What::Rename(_) => None,
        };
        let label = label(cx.t("guilds.threads.nameLabel"), cx);
        let name = framed_on_dialog(&self.name, window, cx).named("thread-name");
        let form = div().flex().flex_col().gap(px(6.)).mb(px(12.));
        vec![form.children(about).child(label).child(name).into_any_element()]
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let name = self.typed(cx);
        match self.what {
            What::Start { guild, channel, message, .. } => Home::ask_there(
                async move |server| create_thread(&server, channel, &name, message).await,
                move |_, thread, cx| cx.defer(move |cx| open(guild, channel, thread.id, cx)),
                cx,
            ),
            // Everybody's told, and so is this.
            What::Rename(thread) => Home::ask_there(
                async move |server| rename_thread(&server, thread, &name).await,
                |_, _, _| {},
                cx,
            ),
        }
    }
}

/// None of these if the channel's gone.
pub fn start(
    (guild, channel): (i64, i64),
    message: Option<&Message>,
    window: &mut Window,
    cx: &mut App,
) {
    let named = Home::of(cx).and_then(|home| {
        let guilds = home.read(cx).guilds();
        Some(guilds.layout(guild)?.channel(channel)?.name.clone())
    });
    let Some(channel_name) = named else { return };
    let text = message.and_then(|message| message.body.text()).cloned().unwrap_or_default();
    let suggested = thread_name(&text, cx.language());
    let message = message.and_then(|message| message.id.stored());
    let what = What::Start { guild, channel, channel_name, message };
    ask(cx.t("guilds.threads.create"), what, suggested, window, cx);
}

pub fn rename(thread: &Thread, window: &mut Window, cx: &mut App) {
    let title = cx.t("guilds.threads.rename");
    ask(title, What::Rename(thread.id), thread.name.clone(), window, cx);
}

fn ask(title: SharedString, what: What, now: String, window: &mut Window, cx: &mut App) {
    let make = |window: &mut Window, cx: &mut Context<FormDialog<ThreadName>>| {
        let (label, says) =
            (cx.t("guilds.threads.nameLabel"), cx.t("guilds.threads.namePlaceholder"));
        let most = Some(LONGEST_THREAD_NAME);
        let name = cx.new(|cx| {
            let mut field = MessageBox::field(Field::Line, "", most, label, says, window, cx);
            field.set_padding(gpui::size(px(12.), px(6.)));
            field.edit(window, cx, |editor| editor.type_text(&now));
            field
        });
        cx.subscribe(&name, |this, _, event, cx| match event {
            BoxEvent::Submitted => this.act(cx),
            _ => cx.notify(),
        })
        .detach();
        ThreadName { what, name }
    };
    fill_in(title, make, window, cx);
}
