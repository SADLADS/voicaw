//! Making a channel or a category, changing one and copying a channel (`guild/ChannelDialog.jsx`, `CategoryDialog.jsx`,
//! `CloneChannelDialog.jsx`).

mod overrides;
mod private;
mod voice;
mod webhooks;

use gpui::{
    AnyElement, App, Context, DismissEvent, Div, Entity, FocusHandle, Focusable, FontWeight,
    SharedString, Window, div, prelude::*, px,
};
use voicaw_client::guilds::{
    Category, Channel, Draft, LONGEST_CHANNEL_NAME, LONGEST_TOPIC, MayMake, VoiceSettings, Whose,
    as_channel_name, ask_guild, change_channel, copy_channel, create_category, create_channel,
    delete_category, delete_channel, rename_category,
};
use voicaw_client::pages::Route;
use voicaw_client::permissions::ChannelType;

use crate::button::{Button, Kind, Size};
use crate::channels::sign_of;
use crate::choices::{Lines, Select, Toggle};
use crate::dialog::WIDTH;
use crate::form::framed_on_dialog;
use crate::form_dialog::{Form, FormDialog, fill_in, hint, small};
use crate::guild_dialogs::{closes_without, field, label};
use crate::home::Home;
use crate::look::Looks;
use crate::menu::Picked;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::pages::go;
use crate::presence::sign_in_line;
use crate::tabs::tabs;
use crate::ui::{colour, text};
use private::Private;
use voice::Voice;

const KINDS: [(ChannelType, &str); 4] = [
    (ChannelType::Text, "guildAdmin.channelDialog.type.text"),
    (ChannelType::Voice, "guildAdmin.channelDialog.type.voice"),
    (ChannelType::List, "guildAdmin.channelDialog.type.list"),
    (ChannelType::Doc, "guildAdmin.channelDialog.type.doc"),
];

/// A field with `now` in it, for a form that's done with Enter.
fn field_of<F: Form>(
    most: usize,
    (label, says): (&'static str, &'static str),
    now: &str,
    window: &mut Window,
    cx: &mut Context<FormDialog<F>>,
) -> Entity<MessageBox> {
    let says = if says.is_empty() { SharedString::default() } else { cx.t(says) };
    let field = field(Some(most), cx.t(label), says, window, cx);
    if !now.is_empty() {
        field.update(cx, |field, cx| field.edit(window, cx, |editor| editor.type_text(now)));
    }
    cx.observe(&field, |_, _, cx| cx.notify()).detach();
    cx.subscribe(&field, |this, _, event, cx| {
        if matches!(event, BoxEvent::Submitted) {
            this.act(cx);
        }
    })
    .detach();
    field
}

fn typed(field: &Entity<MessageBox>, cx: &App) -> String {
    field.read(cx).editor().text().to_owned()
}

fn is_blank(field: &Entity<MessageBox>, cx: &App) -> bool {
    typed(field, cx).trim().is_empty()
}

/// `.vc-form`.
fn form() -> Div {
    div().flex().flex_col().gap(px(6.)).mb(px(12.))
}

fn may_make(guild: i64, cx: &App) -> Option<MayMake> {
    let home = Home::of(cx)?;
    let there = home.read(cx).guilds();
    there.layout(guild).map(|layout| MayMake::of(layout.my_permissions))
}

/// Asks the server for a new channel, and opens it.
fn make_and_open<F: Future<Output = Result<i64, voicaw_client::server::Failure>> + 'static>(
    guild: i64,
    make: impl FnOnce(voicaw_client::server::Server) -> F + 'static,
    cx: &mut App,
) -> Picked {
    Home::ask_there(
        async move |server| {
            let id = make(server.clone()).await?;
            // It's made by now: if this doesn't come, it's told of anyway.
            Ok((id, ask_guild(&server, guild).await.ok()))
        },
        move |home, (id, said), cx| {
            if let Some(said) = said {
                home.put_guild(&said, cx);
            }
            cx.defer(move |cx| go(Route::guild(guild, Some(id)), cx));
        },
        cx,
    )
}

const WIDE: f32 = 640.;

/// A page of the dialog of a channel or a category.
enum Shown {
    /// What's filled in, with Save.
    Own,
    Permissions(Entity<overrides::Page>),
    Webhooks(Entity<webhooks::Page>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    Permissions,
    Webhooks,
}

impl Tab {
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Overview => ("tab-overview", "guildAdmin.channelDialog.tabs.overview"),
            Self::Permissions => ("tab-permissions", "guildAdmin.channelDialog.tabs.permissions"),
            Self::Webhooks => ("tab-webhooks", "guildAdmin.channelDialog.tabs.webhooks"),
        }
    }
}

/// Which of them is seen.
struct Pages {
    guild: i64,
    /// None: it's a new one, which has only the one that's filled in.
    whose: Option<Whose>,
    shown: Shown,
}

impl Pages {
    fn new(guild: i64, whose: Option<Whose>, window: &Window, cx: &mut App) -> Self {
        let mut this = Self { guild, whose, shown: Shown::Own };
        if let Some(first) = this.there(cx).first() {
            this.show(*first, window, cx);
        }
        this
    }

    /// Those that whoever's looking may see.
    fn there(&self, cx: &App) -> Vec<Tab> {
        let (Some(whose), Some(may)) = (self.whose, may_make(self.guild, cx)) else {
            return Vec::new();
        };
        let may_change_webhooks = match whose {
            Whose::Category(_) => false,
            Whose::Channel(id) => Home::of(cx).is_some_and(|home| {
                let there = home.read(cx).guilds();
                let channel = there.layout(self.guild).and_then(|layout| layout.channel(id));
                channel.is_some_and(Channel::may_change_webhooks)
            }),
        };
        let all = [
            (may.channels, Tab::Overview),
            (may.private, Tab::Permissions),
            (may_change_webhooks, Tab::Webhooks),
        ];
        all.into_iter().filter(|(may, _)| *may).map(|(_, tab)| tab).collect()
    }

    fn now(&self) -> Tab {
        match self.shown {
            Shown::Own => Tab::Overview,
            Shown::Permissions(_) => Tab::Permissions,
            Shown::Webhooks(_) => Tab::Webhooks,
        }
    }

    fn show(&mut self, tab: Tab, window: &Window, cx: &mut App) {
        let (guild, Some(whose)) = (self.guild, self.whose) else { return };
        if tab == self.now() {
            return;
        }
        self.shown = match (tab, whose) {
            (Tab::Permissions, _) => {
                Shown::Permissions(cx.new(|cx| overrides::Page::new(guild, whose, cx)))
            }
            (Tab::Webhooks, Whose::Channel(id)) => {
                let name = Home::of(cx).and_then(|home| {
                    let there = home.read(cx).guilds();
                    Some(there.layout(guild)?.channel(id)?.name.clone())
                });
                let name = name.unwrap_or_default();
                Shown::Webhooks(cx.new(|cx| webhooks::Page::new(id, name, window, cx)))
            }
            (Tab::Overview | Tab::Webhooks, _) => Shown::Own,
        };
    }

    /// `it`: where the form has this. None: there's only one page.
    fn tabs<F: Form>(
        &self,
        it: fn(&mut F) -> &mut Self,
        window: &mut Window,
        cx: &mut Context<FormDialog<F>>,
    ) -> Option<Div> {
        let all = self.there(cx);
        if all.len() < 2 {
            return None;
        }
        let names = all.iter().map(|tab| tab.names()).map(|(id, key)| (id, cx.t(key))).collect();
        let open = all.iter().position(|tab| *tab == self.now()).unwrap_or(all.len());
        let dialog = cx.weak_entity();
        let choose = move |at: usize, window: &mut Window, cx: &mut App| {
            let _ = dialog.update(cx, |this, cx| {
                it(&mut this.form).show(all[at], window, cx);
                cx.notify();
            });
        };
        Some(tabs(names, open, choose, window, cx))
    }

    /// Another page than the one that's filled in.
    fn other(&self) -> Option<AnyElement> {
        match &self.shown {
            Shown::Own => None,
            Shown::Permissions(page) => Some(page.clone().into_any_element()),
            Shown::Webhooks(page) => Some(page.clone().into_any_element()),
        }
    }

    fn width(&self) -> f32 {
        if self.now() == Tab::Overview { WIDTH } else { WIDE }
    }

    /// The only button of the others, which have nothing to save.
    fn done<F: Form>(&self, cx: &mut Context<FormDialog<F>>) -> Option<AnyElement> {
        if self.now() == Tab::Overview {
            return None;
        }
        let done = Button::new("done", cx.t("common.done")).kind(Kind::Secondary);
        let done = done.size(Size::Small).called("done");
        Some(done.on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))).into_any_element())
    }
}

struct ChannelForm {
    guild: i64,
    pages: Pages,
    /// The one that's changed, as it was. None: a new one.
    before: Option<Channel>,
    kind: ChannelType,
    name: Entity<MessageBox>,
    topic: Entity<MessageBox>,
    category: Option<i64>,
    nsfw: bool,
    voice: Voice,
    /// Who sees a new one, if that's theirs to say.
    private: Option<Private>,
    /// They're asked whether they're sure.
    is_deleting: bool,
    kinds: FocusHandle,
    categories: FocusHandle,
    covers: FocusHandle,
}

type Dialog = FormDialog<ChannelForm>;

/// In this category, or in none.
pub fn new_channel(guild: i64, category: Option<i64>, window: &mut Window, cx: &mut App) {
    open_channel(guild, None, category, window, cx);
}

pub fn edit_channel(guild: i64, channel: &Channel, window: &mut Window, cx: &mut App) {
    open_channel(guild, Some(channel.clone()), channel.category_id, window, cx);
}

fn open_channel(
    guild: i64,
    before: Option<Channel>,
    category: Option<i64>,
    window: &mut Window,
    cx: &mut App,
) {
    let (Some(home), Some(may)) = (Home::of(cx), may_make(guild, cx)) else { return };
    let title = match &before {
        Some(it) => cx.t_with("guildAdmin.channelDialog.editTitle", &[("name", &it.name)]),
        None => cx.t("guildAdmin.channelDialog.createTitle"),
    };
    let make = |window: &mut Window, cx: &mut Context<Dialog>| {
        let id = before.as_ref().map(|it| it.id);
        let is_there = move |home: &Home| {
            let there = home.guilds();
            let layout = there.layout(guild);
            layout.is_some_and(|it| id.is_none_or(|id| it.channel(id).is_some()))
        };
        closes_without(&home, is_there, cx);
        let named = ("guildAdmin.channelDialog.name", "guildAdmin.channelDialog.namePlaceholder");
        let name = before.as_ref().map_or("", |it| &it.name);
        let name = field_of(LONGEST_CHANNEL_NAME, named, name, window, cx);
        let about = ("guildAdmin.channelDialog.topic", "guildAdmin.channelDialog.topicPlaceholder");
        let topic = before.as_ref().and_then(|it| it.topic.as_deref()).unwrap_or_default();
        let topic = field_of(LONGEST_TOPIC, about, topic, window, cx);
        let kind = before.as_ref().map_or(ChannelType::Text, |it| it.kind);
        let settings = before.as_ref().map_or_else(VoiceSettings::default, VoiceSettings::of);
        let mut form = ChannelForm {
            guild,
            pages: Pages::new(guild, id.map(Whose::Channel), window, cx),
            kind,
            name,
            topic,
            category,
            nsfw: before.as_ref().is_some_and(|it| it.nsfw),
            voice: Voice::new(settings, cx),
            private: (before.is_none() && may.private).then(|| Private::new(guild, cx)),
            before,
            is_deleting: false,
            kinds: cx.focus_handle(),
            categories: cx.focus_handle(),
            covers: cx.focus_handle(),
        };
        if kind == ChannelType::Voice {
            form.voice.ask_regions(cx);
        }
        form
    };
    fill_in(title, make, window, cx);
}

impl ChannelForm {
    fn draft(&self, cx: &App) -> Draft {
        Draft {
            name: typed(&self.name, cx),
            kind: self.kind,
            topic: typed(&self.topic, cx),
            category: self.category,
            nsfw: self.nsfw,
            voice: self.voice.settings,
        }
    }

    fn kinds(&self, cx: &mut Context<Dialog>) -> Div {
        let legend = cx.t("guildAdmin.channelDialog.type.legend");
        let options = KINDS.map(|(kind, key)| {
            let name = cx.t(key);
            let front = colour(cx.colours().fg);
            let inside = div().flex().items_center().gap(px(10.));
            let inside = inside.child(sign_in_line(sign_of(kind), 15., front));
            (name.clone(), inside.child(text(name)).into_any_element())
        });
        let chosen = KINDS.iter().position(|(kind, _)| *kind == self.kind).unwrap_or_default();
        let choose = cx.listener(|this, at: &usize, _, cx| {
            this.form.kind = KINDS[*at].0;
            if this.form.kind == ChannelType::Voice {
                this.form.voice.ask_regions(cx);
            }
            cx.notify();
        });
        let choose = move |at, window: &mut Window, cx: &mut App| choose(&at, window, cx);
        let lines = Lines::new("kind", legend.clone(), options.into(), chosen, &self.kinds, choose);
        div().flex().flex_col().child(label(legend, cx).mb(px(14.))).child(lines)
    }

    fn categories(&self, cx: &mut Context<Dialog>) -> Div {
        let mut ids = vec![None];
        let mut names = vec![cx.t("guildAdmin.channelDialog.noCategory")];
        if let Some(home) = Home::of(cx) {
            let there = home.read(cx).guilds();
            let all = there.layout(self.guild).map(|it| it.categories.as_slice());
            for one in all.unwrap_or_default() {
                ids.push(Some(one.id));
                names.push(one.name.clone().into());
            }
        }
        let chosen = ids.iter().position(|id| *id == self.category).unwrap_or_default();
        let choose = cx.listener(move |this, at: &usize, _, cx| {
            this.form.category = ids[*at];
            cx.notify();
        });
        let words = cx.t("guildAdmin.channelDialog.category");
        let choose = move |at, window: &mut Window, cx: &mut App| choose(&at, window, cx);
        let select = Select::new("category", words, names, chosen, &self.categories, choose);
        div().child(select).named("category")
    }

    fn covers(&self, cx: &mut Context<Dialog>) -> Div {
        let says = ["guildAdmin.channelDialog.nsfw.label", "guildAdmin.channelDialog.nsfw.hint"];
        let change = cx.listener(|this, is_on: &bool, _, cx| {
            this.form.nsfw = *is_on;
            cx.notify();
        });
        let change = move |is_on, window: &mut Window, cx: &mut App| change(&is_on, window, cx);
        let says = says.map(|key| cx.t(key));
        boxed(Toggle::new("nsfw", self.nsfw, says, &self.covers, change), cx).named("nsfw")
    }

    fn delete(&self, cx: &mut Context<Dialog>) -> Option<Picked> {
        let (guild, id) = (self.guild, self.before.as_ref()?.id);
        let ask = async move |server| delete_channel(&server, guild, id).await;
        Some(Home::ask_there(ask, |_, (), _| {}, cx))
    }
}

/// `.private-toggle`, `.nsfw-toggle`.
fn boxed(toggle: Toggle, cx: &App) -> Div {
    let behind = colour(cx.colours().bg_subtle);
    div().mt(px(8.)).mb(px(10.)).py(px(10.)).px(px(12.)).rounded(px(6.)).bg(behind).child(toggle)
}

impl Form for ChannelForm {
    fn button(&self, _: bool, cx: &App) -> SharedString {
        match self.before {
            Some(_) => cx.t("common.save"),
            None => cx.t("guildAdmin.channelDialog.createTitle"),
        }
    }

    fn is_ready(&self, cx: &App) -> bool {
        !is_blank(&self.name, cx)
    }

    fn first(&self, cx: &App) -> Option<FocusHandle> {
        Some(self.name.focus_handle(cx))
    }

    fn width(&self) -> f32 {
        self.pages.width()
    }

    fn parts(&self, _: bool, window: &mut Window, cx: &mut Context<Dialog>) -> Vec<AnyElement> {
        let tabs = self.pages.tabs(|form: &mut Self| &mut form.pages, window, cx);
        if let Some(page) = self.pages.other() {
            return vec![div().children(tabs).child(page).into_any_element()];
        }
        let is_new = self.before.is_none();
        let kinds = is_new.then(|| self.kinds(cx));
        let name = framed_on_dialog(&self.name, window, cx).named("channel-name");
        let typed = typed(&self.name, cx);
        let saved = as_channel_name(&typed);
        let saved = (!saved.is_empty() && saved != typed).then(|| {
            let says = cx.t_with("guildAdmin.channelDialog.willBe", &[("name", &saved)]);
            div().child(hint(says, cx)).named("will-be")
        });
        let is_read = self.kind != ChannelType::Voice;
        let topic = is_read.then(|| {
            let topic = framed_on_dialog(&self.topic, window, cx).named("channel-topic");
            [label(cx.t("guildAdmin.channelDialog.topic"), cx), topic]
        });
        let voice = (!is_read).then(|| self.voice.parts(cx));
        let private = self.private.as_ref().map(|private| {
            let more = match self.kind {
                ChannelType::List => Some("guildAdmin.channelDialog.private.listHint"),
                ChannelType::Doc => Some("guildAdmin.channelDialog.private.docHint"),
                _ => None,
            };
            let mut says = cx.t("guildAdmin.channelDialog.private.hint").to_string();
            if let Some(more) = more {
                says = format!("{says} {}", cx.t(more));
            }
            let says = [cx.t("guildAdmin.channelDialog.private.label"), says.into()];
            private.parts(says, |form: &mut Self| form.private.as_mut(), window, cx)
        });
        let all = form()
            .children(kinds)
            .child(label(cx.t("guildAdmin.channelDialog.name"), cx))
            .child(name)
            .children(saved)
            .children(topic.into_iter().flatten())
            .child(label(cx.t("guildAdmin.channelDialog.category"), cx))
            .child(self.categories(cx))
            .children(is_read.then(|| self.covers(cx)))
            .children(voice)
            .children(private.into_iter().flatten());
        vec![div().children(tabs).child(all).into_any_element()]
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let (guild, now) = (self.guild, self.draft(cx));
        // Everybody's told, and so is this.
        if let Some(before) = self.before.clone() {
            let ask = async move |server| change_channel(&server, guild, &before, &now).await;
            return Home::ask_there(ask, |_, (), _| {}, cx);
        }
        let only = self.private.as_ref().and_then(Private::only);
        let make = async move |server| create_channel(&server, guild, &now, only.as_deref()).await;
        make_and_open(guild, make, cx)
    }

    fn other(&self, _: bool, cx: &mut Context<Dialog>) -> Option<Button> {
        self.before.as_ref()?;
        let delete = Button::new("delete", cx.t("guildAdmin.channelDialog.delete"));
        let delete = delete.kind(Kind::DangerLine).size(Size::Small).called("delete");
        Some(delete.on_press(cx.listener(|this, _, _, cx| {
            this.form.is_deleting = true;
            cx.notify();
        })))
    }

    fn instead(&self, is_busy: bool, cx: &mut Context<Dialog>) -> Vec<AnyElement> {
        if let Some(done) = self.pages.done(cx) {
            return vec![done];
        }
        let Some(before) = self.before.as_ref().filter(|_| self.is_deleting) else {
            return Vec::new();
        };
        let asks = match before.kind {
            ChannelType::List => "guildAdmin.channelDialog.confirmDeleteList",
            ChannelType::Doc => "guildAdmin.channelDialog.confirmDeleteDoc",
            _ => "guildAdmin.channelDialog.confirmDelete",
        };
        let asks = small(cx.t_with(asks, &[("name", &before.name)]), cx);
        let cancel = Button::new("keep", cx.t("common.cancel"));
        let cancel = cancel.kind(Kind::Secondary).size(Size::Small).called("keep").on_press(
            cx.listener(|this, _, _, cx| {
                this.form.is_deleting = false;
                cx.notify();
            }),
        );
        let delete = Button::new("delete-now", cx.t("common.delete"));
        let delete = delete.kind(Kind::Danger).size(Size::Small).called("delete-now");
        let delete = delete.disabled(is_busy).on_press(cx.listener(|this, _, _, cx| {
            if let Some(deleting) = this.form.delete(cx) {
                this.wait_for(deleting, cx);
            }
        }));
        vec![
            asks.flex_1().min_w_0().my(px(4.)).into_any_element(),
            cancel.into_any_element(),
            delete.into_any_element(),
        ]
    }
}

struct CategoryForm {
    guild: i64,
    pages: Pages,
    /// The one that's changed. None: a new one.
    id: Option<i64>,
    name: Entity<MessageBox>,
    private: Option<Private>,
}

/// None: a new one.
pub fn category_settings(
    guild: i64,
    category: Option<&Category>,
    window: &mut Window,
    cx: &mut App,
) {
    let (Some(home), Some(may)) = (Home::of(cx), may_make(guild, cx)) else { return };
    let title = match category {
        Some(_) => cx.t("guildAdmin.categoryDialog.editTitle"),
        None => cx.t("guildAdmin.categoryDialog.createTitle"),
    };
    let id = category.map(|it| it.id);
    let make = |window: &mut Window, cx: &mut Context<FormDialog<CategoryForm>>| {
        let is_there = move |home: &Home| {
            let there = home.guilds();
            let is_one = |it: &Category, id| it.id == id;
            there.layout(guild).is_some_and(|layout| {
                id.is_none_or(|id| layout.categories.iter().any(|it| is_one(it, id)))
            })
        };
        closes_without(&home, is_there, cx);
        let named = ("guildAdmin.categoryDialog.name", "guildAdmin.categoryDialog.namePlaceholder");
        let name = category.map_or("", |it| &it.name);
        let name = field_of(LONGEST_CHANNEL_NAME, named, name, window, cx);
        let private = (id.is_none() && may.private).then(|| Private::new(guild, cx));
        CategoryForm {
            guild,
            pages: Pages::new(guild, id.map(Whose::Category), window, cx),
            id,
            name,
            private,
        }
    };
    fill_in(title, make, window, cx);
}

impl Form for CategoryForm {
    fn button(&self, _: bool, cx: &App) -> SharedString {
        match self.id {
            Some(_) => cx.t("common.save"),
            None => cx.t("guildAdmin.categoryDialog.createTitle"),
        }
    }

    fn is_ready(&self, cx: &App) -> bool {
        !is_blank(&self.name, cx)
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
        let tabs = self.pages.tabs(|form: &mut Self| &mut form.pages, window, cx);
        if let Some(page) = self.pages.other() {
            return vec![div().children(tabs).child(page).into_any_element()];
        }
        let name = framed_on_dialog(&self.name, window, cx).named("category-name");
        let about = self.id.map(|_| hint(cx.t("guildAdmin.categoryDialog.deleteHint"), cx));
        let private = self.private.as_ref().map(|private| {
            let says = [
                cx.t("guildAdmin.categoryDialog.private.label"),
                cx.t("guildAdmin.categoryDialog.private.createHint"),
            ];
            private.parts(says, |form: &mut Self| form.private.as_mut(), window, cx)
        });
        let all = form()
            .child(label(cx.t("guildAdmin.categoryDialog.name"), cx))
            .child(name)
            .children(about)
            .children(private.into_iter().flatten());
        vec![div().children(tabs).child(all).into_any_element()]
    }

    fn width(&self) -> f32 {
        self.pages.width()
    }

    fn instead(&self, _: bool, cx: &mut Context<FormDialog<Self>>) -> Vec<AnyElement> {
        self.pages.done(cx).into_iter().collect()
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let (guild, id) = (self.guild, self.id);
        let name = typed(&self.name, cx).trim().to_owned();
        let only = self.private.as_ref().and_then(Private::only);
        // Everybody's told, and so is this.
        Home::ask_there(
            async move |server| match id {
                Some(id) => rename_category(&server, guild, id, &name).await,
                None => create_category(&server, guild, &name, only.as_deref()).await,
            },
            |_, (), _| {},
            cx,
        )
    }

    /// At once: its channels stay.
    fn other(&self, is_busy: bool, cx: &mut Context<FormDialog<Self>>) -> Option<Button> {
        let (guild, id) = (self.guild, self.id?);
        let delete = Button::new("delete", cx.t("guildAdmin.categoryDialog.delete"));
        let delete = delete.kind(Kind::DangerLine).size(Size::Small).called("delete");
        Some(delete.disabled(is_busy).on_press(cx.listener(move |this, _, _, cx| {
            let ask = async move |server| delete_category(&server, guild, id).await;
            let deleting = Home::ask_there(ask, |_, (), _| {}, cx);
            this.wait_for(deleting, cx);
        })))
    }
}

struct Copy {
    guild: i64,
    channel: Channel,
    name: Entity<MessageBox>,
}

pub fn copy_of(guild: i64, channel: &Channel, window: &mut Window, cx: &mut App) {
    let Some(home) = Home::of(cx) else { return };
    let title = cx.t_with("guildAdmin.cloneChannel.title", &[("name", &channel.name)]);
    let make = |window: &mut Window, cx: &mut Context<FormDialog<Copy>>| {
        let id = channel.id;
        let is_there = move |home: &Home| {
            home.guilds().layout(guild).is_some_and(|it| it.channel(id).is_some())
        };
        closes_without(&home, is_there, cx);
        let named = ("guildAdmin.channelDialog.name", "");
        let name = field_of(LONGEST_CHANNEL_NAME, named, &channel.name, window, cx);
        Copy { guild, channel: channel.clone(), name }
    };
    fill_in(title, make, window, cx);
}

impl Form for Copy {
    fn button(&self, _: bool, cx: &App) -> SharedString {
        cx.t("guildAdmin.cloneChannel.submit")
    }

    fn is_ready(&self, cx: &App) -> bool {
        !is_blank(&self.name, cx)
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
        let about = match self.channel.kind {
            ChannelType::List => "guildAdmin.cloneChannel.hint.list",
            ChannelType::Doc => "guildAdmin.cloneChannel.hint.doc",
            ChannelType::Voice => "guildAdmin.cloneChannel.hint.voice",
            ChannelType::Text | ChannelType::Category => "guildAdmin.cloneChannel.hint.text",
        };
        let words = div()
            .mt(px(14.))
            .mb(px(6.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colour(cx.colours().fg_muted))
            .child(text(cx.t("guildAdmin.channelDialog.name")));
        let name = framed_on_dialog(&self.name, window, cx).named("copy-name");
        let about = small(cx.t(about), cx).mt(px(8.)).mb(px(4.));
        vec![div().child(words).child(name).child(about).into_any_element()]
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let (guild, id, name) = (self.guild, self.channel.id, typed(&self.name, cx));
        make_and_open(guild, async move |server| copy_channel(&server, guild, id, &name).await, cx)
    }
}
