//! Adding a guild, inviting people to one, and what a folder of them looks like (`guild/AddGuildDialog.jsx`,
//! `InviteDialog.jsx`, `FolderSettingsDialog.jsx`).

use gpui::{
    AnyElement, App, ClipboardItem, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, KeyDownEvent, Render, Role, ScrollHandle, SharedString, Stateful, Task,
    Toggled, Window, div, prelude::*, px, relative, rgb,
};
use serde_json::Value;
use voicaw_client::dates::Moment;
use voicaw_client::editor::Field;
use voicaw_client::guilds::rail::{Folder, Item};
use voicaw_client::guilds::{
    Guild, Invite, Level, accept_invite, ask_vanity, create_guild, create_invite,
};
use voicaw_client::pages::Route;
use voicaw_client::permissions::SWATCHES;
use voicaw_client::server::{Failure, Server, invite_code};
use voicaw_client::theme::TEXT_SM;

use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::choices::Select;
use crate::colour_picker::{Chosen, ColourPicker, written};
use crate::dialog::{self, Dialog, actions, body};
use crate::form::{dot, framed_on_dialog};
use crate::form_dialog::{Form, FormDialog, fill_in, hint, small};
use crate::guild_menus::{LEVELS, set_level};
use crate::home::Home;
use crate::look::Looks;
use crate::menu::Picked;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::pages::go;
use crate::session::Sessions;
use crate::ui::{TEXT, colour, text, tip, trouble};

/// Of a guild's name and a folder's.
const MOST: usize = 100;

pub fn label(words: SharedString, cx: &App) -> Div {
    div()
        .mt(px(8.))
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(cx.colours().fg_muted))
        .child(text(words))
}

pub fn field(
    most: Option<usize>,
    label: SharedString,
    says: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<MessageBox> {
    let says = says.into();
    cx.new(|cx| {
        let mut field = MessageBox::field(Field::Line, "", most, label, says, window, cx);
        field.set_padding(gpui::size(px(12.), px(6.)));
        field
    })
}

/// A field with a button after it.
pub fn row(
    field: &Entity<MessageBox>,
    name: &'static str,
    button: Button,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let field = framed_on_dialog(field, window, cx).flex_1().min_w_0().named(name);
    div().flex().items_center().gap(px(8.)).child(field).child(button)
}

fn opens<V: Render + Focusable + EventEmitter<DismissEvent>>(
    title: SharedString,
    inside: Entity<V>,
    window: &mut Window,
    cx: &mut App,
) {
    let dialog = cx.new(|cx| Dialog::new(title, inside, cx));
    dialog::open(dialog, window, cx);
}

/// A guild of one's own, or one somebody asked them into.
struct AddGuild {
    name: Entity<MessageBox>,
    invite: Entity<MessageBox>,
    adding: Option<Task<()>>,
    trouble: Option<SharedString>,
    scroll: ScrollHandle,
}

impl EventEmitter<DismissEvent> for AddGuild {}

impl Focusable for AddGuild {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.focus_handle(cx)
    }
}

pub fn add_guild(window: &mut Window, cx: &mut App) {
    let title = cx.t("guildAdmin.addGuild.title");
    let inside = cx.new(|cx| {
        let says = cx.t("guildAdmin.addGuild.namePlaceholder");
        let name = field(Some(MOST), cx.t("guildAdmin.addGuild.createLabel"), says, window, cx);
        let says = cx.t("guildAdmin.addGuild.invitePlaceholder");
        let invite = field(None, cx.t("guildAdmin.addGuild.joinLabel"), says, window, cx);
        let submits = |does: fn(&mut AddGuild, &mut Context<AddGuild>)| {
            move |this: &mut AddGuild, _, event: &BoxEvent, cx: &mut Context<AddGuild>| match event
            {
                BoxEvent::Submitted => does(this, cx),
                _ => cx.notify(),
            }
        };
        cx.subscribe(&name, submits(AddGuild::create)).detach();
        cx.subscribe(&invite, submits(AddGuild::join)).detach();
        AddGuild { name, invite, adding: None, trouble: None, scroll: ScrollHandle::new() }
    });
    opens(title, inside, window, cx);
}

impl AddGuild {
    fn typed(field: &Entity<MessageBox>, cx: &App) -> String {
        field.read(cx).editor().text().trim().to_owned()
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        let name = Self::typed(&self.name, cx);
        if !name.is_empty() {
            self.add(async move |server| create_guild(&server, &name).await, cx);
        }
    }

    fn join(&mut self, cx: &mut Context<Self>) {
        let typed = Self::typed(&self.invite, cx);
        if let Some(code) = invite_code(&typed).map(str::to_owned) {
            self.add(async move |server| accept_invite(&server, &code).await, cx);
        } else if self.adding.is_none() && !typed.is_empty() {
            self.trouble = Some(cx.t("guildAdmin.addGuild.notAnInvite"));
            cx.notify();
        }
    }

    /// Then it's open.
    fn add<F: Future<Output = Result<Value, Failure>> + 'static>(
        &mut self,
        ask: impl FnOnce(Server) -> F,
        cx: &mut Context<Self>,
    ) {
        if self.adding.is_some() {
            return;
        }
        self.trouble = None;
        let then = |home: &mut Home, said: Value, cx: &mut Context<Home>| {
            home.put_guild(&said, cx);
            if let Some(guild) = said["id"].as_i64() {
                cx.defer(move |cx| go(Route::guild(guild, None), cx));
            }
        };
        let added = Home::ask_there(ask, then, cx);
        self.adding = Some(cx.spawn(async move |this, cx| {
            let added = added.await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                this.adding = None;
                match added {
                    Ok(()) => cx.emit(DismissEvent),
                    Err(why) => this.trouble = Some(why),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for AddGuild {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_busy = self.adding.is_some();
        let is_off =
            |field: &Entity<MessageBox>, cx: &App| is_busy || Self::typed(field, cx).is_empty();
        let create = Button::new("create", cx.t("common.create"))
            .called("create-guild")
            .disabled(is_off(&self.name, cx))
            .on_press(cx.listener(|this, _, _, cx| this.create(cx)));
        let join = Button::new("join", cx.t("guildAdmin.addGuild.join"))
            .kind(Kind::Secondary)
            .called("join-guild")
            .disabled(is_off(&self.invite, cx))
            .on_press(cx.listener(|this, _, _, cx| this.join(cx)));
        let part = |label: Div, row: Div| {
            div().flex().flex_col().gap(px(6.)).mb(px(12.)).child(label).child(row)
        };
        let name = row(&self.name, "guild-name", create, window, cx);
        let name = part(label(cx.t("guildAdmin.addGuild.createLabel"), cx), name);
        let invite = row(&self.invite, "guild-invite", join, window, cx);
        let invite = part(label(cx.t("guildAdmin.addGuild.joinLabel"), cx), invite);
        let why = self.trouble.clone().map(|why| trouble(why, cx).into_any_element());
        let inside = [name.into_any_element(), invite.into_any_element()];
        div()
            .min_h_0()
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .child(body(&self.scroll, inside.into_iter().chain(why), window, cx))
    }
}

const MINUTE: u32 = 60;
const HOUR: u32 = 60 * MINUTE;
const DAY: u32 = 24 * HOUR;
/// After how long an invite can run out, in how many of what.
const AGES: [(u32, &str, u64); 7] = [
    (30 * MINUTE, "guildAdmin.auditLog.age.minutes", 30),
    (HOUR, "guildAdmin.auditLog.age.hours", 1),
    (6 * HOUR, "guildAdmin.auditLog.age.hours", 6),
    (12 * HOUR, "guildAdmin.auditLog.age.hours", 12),
    (DAY, "guildAdmin.auditLog.age.days", 1),
    (7 * DAY, "guildAdmin.auditLog.age.days", 7),
    (30 * DAY, "guildAdmin.auditLog.age.days", 30),
];
/// The first is a week.
const FIRST_AGE: usize = 5;
/// By how many. None at first.
const USES: [u32; 7] = [0, 1, 5, 10, 25, 50, 100];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Copied {
    Link,
    Vanity,
}

/// A link into a guild, made as soon as it opens, or another as somebody chooses.
struct InviteTo {
    guild: i64,
    invite: Option<Invite>,
    link: Entity<MessageBox>,
    /// The guild's own, if it has one.
    vanity: Option<Entity<MessageBox>>,
    copied: Option<Copied>,
    /// Places in [`AGES`], after which is "Never", and in [`USES`].
    age: usize,
    uses: usize,
    selects: [FocusHandle; 2],
    making: Option<Task<()>>,
    trouble: Option<SharedString>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for InviteTo {}

impl Focusable for InviteTo {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Closes what's about something that isn't there any more.
pub fn closes_without<V: EventEmitter<DismissEvent>>(
    home: &Entity<Home>,
    is_there: impl Fn(&Home) -> bool + 'static,
    cx: &mut Context<V>,
) {
    cx.observe(home, move |_, home, cx| {
        if !is_there(home.read(cx)) {
            cx.emit(DismissEvent);
        }
    })
    .detach();
}

pub fn invite_to(guild: &Guild, window: &mut Window, cx: &mut App) {
    let title = cx.t_with("guildAdmin.invite.title", &[("name", &guild.name)]);
    let (guild, home) = (guild.id, Home::of(cx));
    let inside = cx.new(|cx| {
        if let Some(home) = home {
            closes_without(&home, move |home| home.guilds().guild(guild).is_some(), cx);
        }
        let link = field(None, cx.t("guildAdmin.invite.linkLabel"), "", window, cx);
        link.update(cx, |link, cx| link.edit(window, cx, |editor| editor.fix("")));
        let mut this = InviteTo {
            guild,
            invite: None,
            link,
            vanity: None,
            copied: None,
            age: FIRST_AGE,
            uses: 0,
            selects: [cx.focus_handle(), cx.focus_handle()],
            making: None,
            trouble: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        };
        this.make(window, cx);
        InviteTo::ask_for_vanity(guild, window, cx);
        this
    });
    opens(title, inside, window, cx);
}

impl InviteTo {
    fn link_to(code: &str, cx: &mut App) -> String {
        let server = Sessions::of(cx).read(cx).server();
        server.map_or_else(String::new, |server| server.place().invite_link(code))
    }

    fn make(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        (self.trouble, self.copied) = (None, None);
        let guild = self.guild;
        let age = AGES.get(self.age).map_or(0, |(seconds, ..)| *seconds);
        let uses = USES[self.uses];
        // The last one that was asked for is the one that's shown.
        self.making = Some(cx.spawn_in(window, async move |this, cx| {
            let made = create_invite(&server, guild, age, uses).await;
            let _ = this.update_in(cx, |this, window, cx| {
                match made {
                    Ok(invite) => {
                        let link = Self::link_to(&invite.code, cx);
                        this.link.update(cx, |field, cx| {
                            field.edit(window, cx, |editor| editor.fix(&link));
                        });
                        this.invite = Some(invite);
                    }
                    Err(failure) => this.trouble = Some(failure.text(cx.language(), None).into()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn ask_for_vanity(guild: i64, window: &Window, cx: &mut Context<Self>) {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        cx.spawn_in(window, async move |this, cx| {
            // Without it there's still the other link.
            let Ok(vanity) = ask_vanity(&server, guild).await else { return };
            let Some(code) = vanity.code else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                let link = Self::link_to(&code, cx);
                let vanity = field(None, cx.t("guildAdmin.invite.vanityLabel"), "", window, cx);
                vanity.update(cx, |field, cx| field.edit(window, cx, |it| it.fix(&link)));
                this.vanity = Some(vanity);
                cx.notify();
            });
        })
        .detach();
    }

    fn copy(&mut self, which: Copied, cx: &mut Context<Self>) {
        let field = match which {
            Copied::Link => Some(&self.link),
            Copied::Vanity => self.vanity.as_ref(),
        };
        if let Some(field) = field {
            let link = field.read(cx).editor().text().to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(link));
            self.copied = Some(which);
            cx.notify();
        }
    }

    fn copy_button(&self, which: Copied, cx: &Context<Self>) -> Button {
        let is_copied = self.copied == Some(which);
        let says = cx.t(if is_copied { "common.copied" } else { "common.copy" });
        let (id, kind) = match which {
            Copied::Link => ("copy-invite", Kind::Primary),
            Copied::Vanity => ("copy-vanity", Kind::Secondary),
        };
        let copy = cx.listener(move |this, _, _, cx| this.copy(which, cx));
        Button::new(id, says).kind(kind).called(id).on_press(copy)
    }

    /// Until when, and how often.
    fn summary(invite: &Invite, cx: &App) -> SharedString {
        let until = match invite.expires_at {
            None => cx.t("guildAdmin.auditLog.changes.neverExpires"),
            Some(at) => {
                let date = cx.dates().date_and_time(Moment::here(at * 1000));
                cx.t_with("guildAdmin.invite.expires", &[("date", &date)])
            }
        };
        match invite.max_uses {
            Some(uses) if uses > 0 => {
                let uses = cx.t_count("guildAdmin.invite.uses", uses.into(), &[]);
                format!("{until} · {uses}").into()
            }
            _ => until,
        }
    }

    fn choices(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let ages = AGES.iter().map(|(_, key, count)| cx.t_count(key, *count, &[]));
        let ages = ages.chain([cx.t("guildAdmin.invite.never")]).collect();
        let uses = USES.iter().map(|uses| match uses {
            0 => cx.t("guildAdmin.invite.noLimit"),
            uses => cx.t_count("guildAdmin.invite.uses", u64::from(*uses), &[]),
        });
        let uses = uses.collect();
        let select = |id: &'static str,
                      key: SharedString,
                      options: Vec<SharedString>,
                      chosen: usize,
                      focus: &FocusHandle,
                      place: fn(&mut Self) -> &mut usize| {
            let this = cx.weak_entity();
            let choose = move |at, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    *place(this) = at;
                    cx.notify();
                });
            };
            let select = Select::new(id, key.clone(), options, chosen, focus, choose);
            let select = div().w_full().named(id).child(select);
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(label(key, cx))
                .child(select)
        };
        let [age, use_] = &self.selects;
        let after = cx.t("guildAdmin.invite.expireAfter");
        let most = cx.t("guildAdmin.invite.maxUses");
        div()
            .mt(px(12.))
            .flex()
            .items_start()
            .gap(px(8.))
            .child(select("invite-age", after, ages, self.age, age, |it| &mut it.age))
            .child(select("invite-uses", most, uses, self.uses, use_, |it| &mut it.uses))
    }
}

impl Render for InviteTo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // As large as the rest: only a form's are small.
        let plain = |words: SharedString| div().child(text(words)).into_any_element();
        let copy = self.copy_button(Copied::Link, cx).disabled(self.invite.is_none());
        let mut inside: Vec<AnyElement> = vec![
            plain(cx.t("guildAdmin.invite.linkLabel")),
            row(&self.link, "invite-link", copy, window, cx).into_any_element(),
        ];
        inside.extend(self.invite.as_ref().map(|invite| hint(Self::summary(invite, cx), cx)));
        if let Some(vanity) = self.vanity.clone() {
            let copy = self.copy_button(Copied::Vanity, cx);
            inside.push(plain(cx.t("guildAdmin.invite.vanityLabel")));
            inside.push(row(&vanity, "vanity-link", copy, window, cx).into_any_element());
            inside.push(hint(cx.t("guildAdmin.invite.vanityHint"), cx));
        }
        inside.push(self.choices(cx).into_any_element());
        let another = Button::new("make-invite", cx.t("guildAdmin.invite.generate"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("make-invite")
            .on_press(cx.listener(|this, _, window, cx| this.make(window, cx)));
        inside.push(div().flex().mt(px(12.)).child(another).into_any_element());
        inside.extend(self.trouble.clone().map(|why| trouble(why, cx).into_any_element()));
        div()
            .track_focus(&self.focus)
            .min_h_0()
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .child(body(&self.scroll, inside, window, cx))
    }
}

/// What a folder's called and its colour.
struct FolderLook {
    folder: Folder,
    name: Entity<MessageBox>,
    colour: Option<u32>,
    /// While any other colour is chosen.
    picker: Option<Entity<ColourPicker>>,
}

/// One of the colours to pick from. `name`: to find it by, and its id.
fn swatch(
    name: SharedString,
    label: SharedString,
    is_chosen: bool,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colours = cx.colours();
    let focus = own_focus(name.clone().into(), window, cx).tab_stop(true);
    let called = name.clone();
    div()
        .id(name)
        .named_as(|| called.to_string())
        .role(Role::RadioButton)
        .aria_label(label.clone())
        .aria_selected(is_chosen)
        .tooltip(tip(label))
        .track_focus(&focus)
        .relative()
        .size(px(28.))
        .rounded(px(4.))
        .border_2()
        .border_color(gpui::transparent_black())
        .cursor_pointer()
        .when(is_chosen, |it| {
            let inner = div().absolute().inset_0().rounded(px(2.)).border_2();
            it.border_color(colour(colours.fg))
                .child(inner.border_color(colour(colours.bg_elevated)))
        })
        .children(ring(&focus, 4., 2., window, cx))
}

/// Today's own, until there's one.
const FIRST_OWN: u32 = 0x99_aa_b5;

impl FolderLook {
    fn choose(&mut self, to: Option<u32>, window: &Window, cx: &mut Context<FormDialog<Self>>) {
        self.colour = to;
        if let (Some(picker), Some(to)) = (&self.picker, to) {
            picker.update(cx, |picker, cx| picker.show(to, window, cx));
        }
        cx.notify();
    }

    fn swatches(
        &self,
        window: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> impl IntoElement + use<> {
        let colours = cx.colours();
        let usual = cx.t("app.sidebar.folder.defaultColour");
        let usual = swatch("colour default".into(), usual, self.colour.is_none(), window, cx)
            .w(px(62.))
            .bg(colour(colours.fg_muted))
            .on_click(cx.listener(|this, _, window, cx| this.form.choose(None, window, cx)));
        let all: Vec<_> = SWATCHES
            .into_iter()
            .map(|one| {
                let code = written(one);
                let name = format!("colour {code}").into();
                swatch(name, code.into(), self.colour == Some(one), window, cx)
                    .bg(rgb(one))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.form.choose(Some(one), window, cx);
                    }))
            })
            .collect();
        let own = self.colour.filter(|own| !SWATCHES.contains(own));
        let label = cx.t("app.sidebar.folder.customColour");
        let own = swatch("colour custom".into(), label, own.is_some(), window, cx)
            .bg(rgb(self.colour.unwrap_or(FIRST_OWN)))
            .border_dashed()
            .border_color(colour(colours.border_light))
            .on_click(cx.listener(|this, _, window, cx| this.form.open_picker(window, cx)));
        div()
            .id("folder-colours")
            .role(Role::RadioGroup)
            .aria_label(cx.t("app.sidebar.folder.colour"))
            .max_w(px(360.))
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .child(usual)
            .children(all)
            .child(own)
    }

    fn open_picker(&mut self, window: &mut Window, cx: &mut Context<FormDialog<Self>>) {
        cx.notify();
        if self.picker.take().is_some() {
            return;
        }
        let first = self.colour.unwrap_or(FIRST_OWN);
        let label = cx.t("app.sidebar.folder.customColour");
        let picker = cx.new(|cx| ColourPicker::new(label, first, window, cx));
        cx.subscribe(&picker, |this, _, Chosen(chosen), cx| {
            this.form.colour = Some(*chosen);
            cx.notify();
        })
        .detach();
        self.picker = Some(picker);
    }
}

impl Form for FolderLook {
    fn button(&self, _: bool, cx: &App) -> SharedString {
        cx.t("common.save")
    }

    fn is_ready(&self, _: &App) -> bool {
        true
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
        let name = framed_on_dialog(&self.name, window, cx).named("folder-name");
        let swatches = self.swatches(window, cx);
        let all = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .mb(px(12.))
            .child(label(cx.t("app.sidebar.folder.name"), cx))
            .child(name)
            .child(text(cx.t("app.sidebar.folder.colour")))
            .child(swatches)
            .children(self.picker.clone().map(|picker| div().mt(px(6.)).child(picker)));
        vec![all.into_any_element()]
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let name = Some(self.name.read(cx).editor().text().trim().to_owned());
        let name = name.filter(|name| !name.is_empty());
        let (id, color) = (self.folder.id, self.colour);
        change_rail(cx, |items| {
            let changed = |item| match item {
                Item::Folder(folder) if folder.id == id => {
                    Item::Folder(Folder { name: name.clone(), color, ..folder })
                }
                item => item,
            };
            items.into_iter().map(changed).collect()
        });
        Task::ready(Ok(()))
    }
}

/// Makes another rail of what's there now.
pub fn change_rail(cx: &mut App, change: impl FnOnce(Vec<Item>) -> Vec<Item>) {
    if let Some(home) = Home::of(cx) {
        let items = change(home.read(cx).guilds().rail());
        home.update(cx, |home, cx| home.set_rail(&items, cx));
    }
}

pub fn folder_there(home: &Home, id: i64) -> bool {
    let is_it = |item: &Item| matches!(item, Item::Folder(folder) if folder.id == id);
    home.guilds().rail().iter().any(is_it)
}

pub fn folder_settings(folder: &Folder, window: &mut Window, cx: &mut App) {
    let Some(home) = Home::of(cx) else { return };
    let (title, folder) = (cx.t("app.sidebar.folder.settings"), folder.clone());
    let make = |window: &mut Window, cx: &mut Context<FormDialog<FolderLook>>| {
        let id = folder.id;
        closes_without(&home, move |home| folder_there(home, id), cx);
        let unnamed = Folder { name: None, ..folder.clone() };
        let says = home.read(cx).guilds().folder_name(&unnamed);
        let name = field(Some(MOST), cx.t("app.sidebar.folder.name"), says, window, cx);
        if let Some(now) = &folder.name {
            name.update(cx, |name, cx| name.edit(window, cx, |editor| editor.type_text(now)));
        }
        cx.subscribe(&name, |this, _, event, cx| {
            if matches!(event, BoxEvent::Submitted) {
                this.act(cx);
            }
        })
        .detach();
        FolderLook { colour: folder.color, folder, name, picker: None }
    };
    fill_in(title, make, window, cx);
}

/// Which messages of a guild somebody's told of (`NotificationDialog.jsx`), kept as soon as it's picked.
struct Told {
    guild: i64,
    level: Level,
    /// The one before is chosen again if it can't be kept.
    keeping: Option<Task<()>>,
    trouble: Option<SharedString>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for Told {}

impl Focusable for Told {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

pub fn notification_settings(guild: i64, window: &mut Window, cx: &mut App) {
    let Some(home) = Home::of(cx) else { return };
    let level = home.read(cx).guilds().layout(guild).map(|layout| layout.my_level);
    let Some(level) = level else { return };
    let title = cx.t("guildAdmin.guildMenu.notifications");
    let inside = cx.new(|cx| {
        closes_without(&home, move |home| home.guilds().guild(guild).is_some(), cx);
        let (scroll, focus) = (ScrollHandle::new(), cx.focus_handle());
        Told { guild, level, keeping: None, trouble: None, scroll, focus }
    });
    opens(title, inside, window, cx);
}

impl Told {
    fn choose(&mut self, level: Level, cx: &mut Context<Self>) {
        if self.level == level {
            return;
        }
        let before = std::mem::replace(&mut self.level, level);
        self.trouble = None;
        let kept = set_level(self.guild, level, cx);
        self.keeping = Some(cx.spawn(async move |this, cx| {
            if let Err(why) = kept.await {
                let _ = this.update(cx, |this, cx| {
                    (this.level, this.trouble) = (before, Some(why));
                    cx.notify();
                });
            }
        }));
        cx.notify();
    }

    /// All of them are one stop for Tab.
    fn on_key(&mut self, key: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let count = LEVELS.len();
        let at = LEVELS.iter().position(|(level, _)| *level == self.level).unwrap_or_default();
        let to = match key.keystroke.key.as_str() {
            "down" | "right" => (at + 1) % count,
            "up" | "left" => (at + count - 1) % count,
            _ => return,
        };
        cx.stop_propagation();
        self.choose(LEVELS[to].0, cx);
    }

    fn level(&self, at: usize, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        const HINTS: [&str; 3] = [
            "guildAdmin.notifyLevels.all.hint",
            "guildAdmin.notifyLevels.mentions.hint",
            "guildAdmin.notifyLevels.none.hint",
        ];
        let (level, key) = LEVELS[at];
        let (is_chosen, words, says) = (self.level == level, cx.t(key), cx.t(HINTS[at]));
        let focus = is_chosen.then_some(&self.focus);
        let name = words.clone();
        div()
            .id(("level", at))
            .named_as(|| format!("level {name}"))
            .role(Role::RadioButton)
            .aria_label(words.clone())
            .aria_description(says.clone())
            .aria_toggled(if is_chosen { Toggled::True } else { Toggled::False })
            .flex()
            .items_start()
            .gap(px(10.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.choose(level, cx);
            }))
            .child(div().mt(px(4.)).child(dot(is_chosen, 16., focus, window, cx)))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().font_weight(FontWeight::BOLD).child(text(words)))
                    .child(small(says, cx).ml(px(5.)).mt(px(2.))),
            )
    }
}

impl Render for Told {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let legend = cx.t("guildAdmin.notifications.legend");
        let words = div()
            .mt(px(14.))
            // 10 px between all of them, but 6 under this.
            .mb(px(-4.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colour(cx.colours().fg_muted))
            .child(text(legend.clone()));
        let levels: Vec<_> = (0..LEVELS.len()).map(|at| self.level(at, window, cx)).collect();
        let levels = div()
            .id("levels")
            .role(Role::RadioGroup)
            .aria_label(legend)
            .track_focus(&self.focus.clone().tab_stop(true))
            .on_key_down(cx.listener(Self::on_key))
            .pb(px(10.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(words)
            .children(levels);
        let mut inside = vec![levels.into_any_element()];
        inside.push(hint(cx.t("guildAdmin.notifications.deviceHint"), cx));
        inside.extend(self.trouble.clone().map(|why| trouble(why, cx).into_any_element()));
        let done = Button::new("done", cx.t("common.done"))
            .size(Size::Small)
            .called("done")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        div()
            .min_h_0()
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .child(body(&self.scroll, inside, window, cx))
            .child(actions(cx).child(done))
    }
}
