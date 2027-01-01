//! The list beside a guild's pages (`guild/GuildSidebar.jsx`): its name, with a menu, and its channels in their categories,
//! each with the threads somebody follows and whoever's in it to talk.

mod carrying;
mod dragging;
mod talking;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, DismissEvent, Div, Entity, FontWeight, Hsla, MouseButton,
    MouseDownEvent, Pixels, Render, Role, ScrollHandle, SharedString, Stateful, Styled,
    Subscription, Window, div, prelude::*, px, relative, rgb,
};
use voicaw_client::guilds::{
    Category, Channel, Guild, Guilds, Layout, Moving, Muted, Thread, Watched,
};
use voicaw_client::pages::Route;
use voicaw_client::permissions::{ChannelType, Permissions};
use voicaw_client::theme::{HEADER_HEIGHT, RADIUS_MD, TEXT_BODY, TEXT_LG, TEXT_MD, Theme};

use carrying::Carrying;
use dragging::{Dragging, lifted};
use talking::Talking;

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::channel_dialogs::{category_settings, edit_channel, new_channel};
use crate::clock::now;
use crate::directs::badge;
use crate::guild_menus::{head_menu, show_category_menu, show_channel_menu, show_list_menu};
use crate::home::Home;
use crate::look::Looks;
use crate::menu::{self, Menu};
use crate::named::Named;
use crate::pages::{Pages, go};
use crate::presence::{changing_sign_in_line, sign_in_line};
use crate::rail::pip;
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{TEXT, colour, icon, placed, text, tip};
use crate::voice::tabular;

/// What's muted fades to, and does under the pointer.
const FADED: (f32, f32) = (0.45, 0.8);
/// How far in what belongs to a voice channel is.
const INSIDE: f32 = 30.;
/// The open channel's sign over it at Christmas.
pub const GOLD: u32 = 0xffc94d;
/// The lights that channels' signs take turns in at Christmas.
const LIGHTS: [u32; 5] = [0xff5a5f, GOLD, 0x63aaff, 0x62d88a, 0xffebc2];

pub struct Channels {
    home: Entity<Home>,
    pages: Entity<Pages>,
    scroll: ScrollHandle,
    /// Where its name is.
    head: Rc<Cell<Bounds<Pixels>>>,
    /// While that's open.
    menu: Option<Subscription>,
    /// The press before a click closed the menu.
    has_closed: bool,
    dragging: Dragging,
    carrying: Carrying,
    talking: Talking,
}

/// Its channels are listed again, or not any more.
pub fn toggle(category: i64, cx: &mut App) {
    cx.change_settings(|settings| {
        if !settings.closed_categories.remove(&category) {
            settings.closed_categories.insert(category);
        }
    });
}

/// What there is to say of a channel or a thread.
#[derive(Clone, Copy)]
struct Signs {
    is_open: bool,
    is_unread: bool,
    mentions: u64,
}

/// What's open, and since when things are muted or not.
struct Now<'a> {
    guilds: &'a Guilds,
    channel: Option<i64>,
    thread: Option<i64>,
    /// What's written in the voice channel that's open is, too.
    has_chat: bool,
    /// In seconds.
    at: i64,
}

impl Now<'_> {
    fn is_muted(&self, what: Muted) -> bool {
        self.guilds.is_muted(what, self.at)
    }

    /// `is_seen`: what's new there is, while the app's in front.
    fn signs(&self, id: i64, is_open: bool, is_seen: bool) -> Signs {
        let is_seen = is_seen && self.guilds.is_in_front();
        let unread = self.guilds.unread().iter().find(|it| it.channel == id && !is_seen);
        Signs {
            is_open,
            is_unread: unread.is_some() && !self.is_muted(Muted::Channel(id)),
            mentions: unread.map_or(0, |it| it.mentions),
        }
    }

    fn channel(&self, channel: &Channel) -> Signs {
        let is_open = self.channel == Some(channel.id);
        // What's written in a voice channel isn't seen by being there.
        let is_seen = is_open && (channel.kind != ChannelType::Voice || self.has_chat);
        self.signs(channel.id, is_open, is_seen)
    }

    fn thread(&self, thread: &Thread) -> Signs {
        let is_open = self.thread == Some(thread.id);
        self.signs(thread.id, is_open, is_open)
    }

    /// Listed even while its category is closed.
    fn stands_out(&self, channel: &Channel, layout: &Layout) -> bool {
        let has_news = |signs: Signs| signs.is_unread || signs.mentions > 0;
        let signs = self.channel(channel);
        signs.is_open
            || has_news(signs)
            || followed(layout, channel.id).any(|thread| has_news(self.thread(thread)))
    }
}

fn followed(layout: &Layout, channel: i64) -> impl Iterator<Item = &Thread> {
    layout.threads.iter().filter(move |thread| thread.joined && thread.parent_id == channel)
}

/// A channel as it's listed.
struct Row {
    channel: Channel,
    signs: Signs,
    /// By itself or with its category.
    is_muted: bool,
    has_own_mute: bool,
    /// They may change it, or its webhooks.
    may_change: bool,
    /// Pressing it is being in it.
    is_joined: bool,
    threads: Vec<(Thread, Signs)>,
}

impl Row {
    fn new(channel: &Channel, layout: &Layout, now: &Now) -> Self {
        let what = Muted::Channel(channel.id);
        let threads = followed(layout, channel.id);
        Self {
            channel: channel.clone(),
            signs: now.channel(channel),
            is_muted: now.is_muted(what),
            has_own_mute: now.guilds.has_own_mute(what, now.at),
            may_change: layout.my_permissions.has(Permissions::MANAGE_CHANNELS)
                || channel.may_change_webhooks(),
            is_joined: channel.kind == ChannelType::Voice
                && channel.my_permissions.has(Permissions::CONNECT),
            threads: threads.map(|thread| (thread.clone(), now.thread(thread))).collect(),
        }
    }
}

struct Section {
    category: Option<Category>,
    is_closed: bool,
    is_muted: bool,
    /// They may change it, and make channels in it.
    may_change: bool,
    rows: Vec<Row>,
}

impl Channels {
    pub fn new(home: Entity<Home>, cx: &mut Context<Self>) -> Self {
        let pages = Pages::of(cx);
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe(&pages, |_, _, cx| cx.notify()).detach();
        let (scroll, head) = (ScrollHandle::new(), Rc::default());
        Self {
            home,
            pages,
            scroll,
            head,
            menu: None,
            has_closed: false,
            dragging: Dragging::default(),
            carrying: Carrying::default(),
            talking: Talking::default(),
        }
    }

    /// The guild that's open, and what's in it once that's known.
    fn open(&self, cx: &App) -> Option<(Guild, Option<Vec<Section>>)> {
        let Some(Route::Guild { guild, channel, thread, has_chat, .. }) = self.pages.read(cx).now()
        else {
            return None;
        };
        let guilds = self.home.read(cx).guilds();
        let of = guilds.guild(*guild)?.clone();
        let now = Now {
            guilds: &guilds,
            channel: *channel,
            thread: *thread,
            has_chat: *has_chat,
            at: now() / 1000,
        };
        let Some(layout) = guilds.layout(*guild) else { return Some((of, None)) };
        let closed = &cx.settings().closed_categories;
        let sections = layout.grouped().into_iter().map(|group| {
            let id = group.category.map(|category| category.id);
            let is_closed = id.is_some_and(|id| closed.contains(&id));
            let shown = |channel: &&&Channel| !is_closed || now.stands_out(channel, layout);
            let rows = group.channels.iter().filter(shown);
            Section {
                category: group.category.cloned(),
                is_closed,
                is_muted: id.is_some_and(|id| now.is_muted(Muted::Category(id))),
                may_change: layout.my_permissions.has(Permissions::MANAGE_CHANNELS),
                rows: rows.map(|channel| Row::new(channel, layout, &now)).collect(),
            }
        });
        Some((of, Some(sections.collect())))
    }

    fn head(&self, guild: &Guild, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let colours = cx.side_colours();
        let focus = own_focus("guild-head".into(), window, cx).tab_stop(true);
        let is_open = self.menu.is_some();
        let sign = if is_open { icon::XMARK } else { icon::CHEVRON_DOWN };
        let (name, of) = (guild.name.clone(), guild.clone());
        let under = colour(colours.bg_hover);
        div()
            .id("guild-head")
            .named("guild-head")
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_expanded(is_open)
            .track_focus(&focus)
            .relative()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b_1()
            .border_color(colour(colours.border_dark))
            .text_size(px(TEXT_LG))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(move |it| it.bg(under))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, _| this.has_closed = this.menu.is_some()),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if !std::mem::take(&mut this.has_closed) {
                    this.show_menu(&of, window, cx);
                }
            }))
            .child(placed(&self.head))
            .child(div().flex_1().min_w_0().truncate().child(text(name)))
            .child(sign_in_line(sign, TEXT_LG, colour(colours.fg)))
            .children(ring(&focus, 0., 0., window, cx))
    }

    fn show_menu(&mut self, guild: &Guild, window: &mut Window, cx: &mut Context<Self>) {
        // 8 px from either side of the list.
        let mut under = self.head.get();
        under.origin.x += px(8.);
        under.size.width -= px(16.);
        let Some(menu) = head_menu(guild, under, window, cx) else { return };
        self.menu = Some(cx.subscribe(&menu, |this, _: Entity<Menu>, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        }));
        menu::show(menu, window, cx);
        cx.notify();
    }

    fn category(
        guild: i64,
        category: &Category,
        section: &Section,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let colours = cx.side_colours();
        let (id, name) = (category.id, category.name.clone());
        let group: SharedString = format!("category {id}").into();
        let focus = own_focus(group.clone().into(), window, cx).tab_stop(true);
        let (front, under) = (colour(colours.fg_muted), colour(colours.fg));
        let arrow = if section.is_closed { icon::CHEVRON_RIGHT } else { icon::CHEVRON_DOWN };
        let sign = |path, size| {
            let group = group.clone();
            changing_sign_in_line(path, size, move |it| {
                it.text_color(front).group_hover(group, move |it| it.text_color(under))
            })
        };
        let bell = section.is_muted.then(|| muted_bell(sign(icon::BELL_SLASH, 11.), cx));
        let line: SharedString = format!("line of {group}").into();
        let buttons = section.may_change.then(|| {
            let (gear, plus) = (format!("settings of {name}"), format!("add to {name}"));
            let named: &[(&str, &dyn std::fmt::Display)] = &[("name", &name)];
            let label = cx.t_with("guilds.sidebar.editCategoryNamed", named);
            let says = (label, cx.t("guilds.sidebar.editCategory"));
            let of = category.clone();
            let change = move |window: &mut Window, cx: &mut App| {
                category_settings(guild, Some(&of), window, cx);
            };
            let gear = line_button(
                (gear, icon::GEAR),
                says,
                There::Under(line.clone()),
                change,
                window,
                cx,
            );
            let label = cx.t_with("guilds.sidebar.createChannelIn", named);
            let says = (label, cx.t("guilds.sidebar.createChannelShort"));
            let make = move |window: &mut Window, cx: &mut App| {
                new_channel(guild, Some(id), window, cx);
            };
            [
                gear,
                line_button((plus, icon::PLUS), says, There::Under(line.clone()), make, window, cx),
            ]
        });
        let of = category.clone();
        let toggle = div()
            .id(group.clone())
            .named_as(|| format!("category {name}"))
            .group(group.clone())
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_expanded(!section.is_closed)
            .track_focus(&focus)
            .relative()
            .flex_1()
            .min_w_0()
            .py(px(2.))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(front)
            .hover(move |it| it.text_color(under))
            .cursor_pointer()
            .on_click(move |_, _, cx| toggle(id, cx))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .when(section.is_muted, |it| it.opacity(0.6))
                    .child(div().flex_none().w(px(10.)).child(sign(arrow, 9.)))
                    .child(div().min_w_0().truncate().child(text(name.clone())))
                    .children(bell),
            )
            .children(ring(&focus, 0., 0., window, cx));
        div()
            .id(line.clone())
            .group(line)
            .w_full()
            .pr(px(4.))
            .flex()
            .items_center()
            .gap(px(2.))
            .on_mouse_down(MouseButton::Right, move |press, window, cx| {
                cx.stop_propagation();
                show_category_menu(guild, &of, press.position, window, cx);
            })
            .child(toggle)
            .children(buttons.into_iter().flatten())
    }

    /// `place`: how many there are over it in its category, with what's under those.
    fn channel(
        &self,
        guild: i64,
        row: &Row,
        place: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let Row { channel, signs, is_muted, has_own_mute, is_joined, .. } = row;
        let is_joined = *is_joined && Sessions::of(cx).read(cx).config().has_calls;
        let colours = cx.side_colours();
        let route = Route::guild(guild, Some(channel.id));
        let looks = Looked { is_faded: *is_muted && !signs.is_open, ..Looked::of(*signs) };
        let group: SharedString = format!("channel {}", channel.id).into();
        let front = if signs.is_open || signs.is_unread { colours.fg } else { colours.fg_muted };
        let (front, under) = (colour(front), colour(colours.fg));
        let is_christmas = cx.theme() == Theme::Christmas;
        let light = is_christmas.then(|| Hsla::from(rgb(LIGHTS[place % LIGHTS.len()])));
        let sign = {
            let group = group.clone();
            changing_sign_in_line(sign_of(channel.kind), TEXT_BODY, move |it| match light {
                Some(light) => it.text_color(light),
                None => it.text_color(front).group_hover(group, move |it| it.text_color(under)),
            })
        };
        let lock = channel.private.then(|| lock(light.unwrap_or(front), cx));
        let sign = looks
            .fading(div().id("sign"), &group)
            .flex_none()
            .relative()
            .w(px(16.))
            .when(!is_christmas && !looks.is_faded, |it| it.opacity(0.8))
            .when(channel.private, |it| it.tooltip(tip(cx.t("guilds.channelIcon.privateChannel"))))
            .child(sign)
            .children(lock);
        let bell = has_own_mute.then(|| {
            let bell = changing_sign_in_line(icon::BELL_SLASH, 11., |it| {
                let group = group.clone();
                it.text_color(front).group_hover(group, move |it| it.text_color(under))
            });
            muted_bell(bell, cx)
        });
        // What's written there, without being in it.
        let chat = (channel.kind == ChannelType::Voice).then(|| {
            let label = cx.t_with("guilds.sidebar.openChatNamed", &[("name", &channel.name)]);
            let says = (label, cx.t("guilds.sidebar.openChat"));
            let (name, id) = (format!("chat of {}", channel.name), channel.id);
            let open = move |_: &mut Window, cx: &mut App| go(Route::voice_chat(guild, id), cx);
            let there = match (signs.is_open, signs.is_unread || signs.mentions > 0) {
                (true, _) => There::Always,
                (false, true) => There::Bright,
                (false, false) => There::Under(group.clone()),
            };
            line_button((name, icon::MESSAGE), says, there, open, window, cx).mr(px(4.))
        });
        let gear = row.may_change.then(|| {
            let label = cx.t_with("guilds.sidebar.editChannelNamed", &[("name", &channel.name)]);
            let says = (label, cx.t("guilds.sidebar.editChannel"));
            let of = channel.clone();
            let change =
                move |window: &mut Window, cx: &mut App| edit_channel(guild, &of, window, cx);
            let name = format!("settings of {}", channel.name);
            let there = match signs.is_open {
                true => There::Always,
                false => There::Under(group.clone()),
            };
            line_button((name, icon::GEAR), says, there, change, window, cx).mr(px(4.))
        });
        let of = channel.clone();
        let inside = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .py(px(6.))
            .px(px(8.))
            .gap(px(6.))
            .child(sign)
            .child(looks.fading(name_of(channel.name.clone()), &group))
            .children(row.limit(cx).map(|limit| looks.fading(limit, &group)))
            .children(bell.map(|bell| looks.fading(bell, &group)))
            .children(count(signs.mentions, place % 2 == 1, &channel.name, cx));
        listed(&channel.name, "channel", (route, is_joined), looks, window, cx)
            .my(px(1.))
            .rounded(px(RADIUS_MD))
            .when(signs.is_open, |it| it.bg(colour(colours.accent_soft)))
            .when(self.carrying.is_over(channel.id), |it| {
                let line = div().named("goes-there").absolute().inset_0().border_2();
                let line = line.rounded(px(4.)).border_color(colour(colours.online));
                let it = it.rounded(px(4.)).child(line);
                if signs.is_open { it } else { it.bg(colour(colours.bg_hover)) }
            })
            .on_mouse_down(MouseButton::Right, move |press, window, cx| {
                cx.stop_propagation();
                show_channel_menu(guild, &of, press.position, window, cx);
            })
            .child(inside)
            .children(chat)
            .children(gear)
    }

    /// Under its channel, with a line that leads to it.
    fn thread(
        guild: i64,
        thread: &Thread,
        signs: Signs,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let colours = cx.side_colours();
        let route = Route::thread(guild, thread.parent_id, thread.id, true);
        let line = div()
            .absolute()
            .left(px(2.))
            .top(px(-6.))
            .w(px(9.))
            .h(px(18.))
            .border_l_2()
            .border_b_2()
            .border_color(colour(colours.border_light))
            .rounded_bl(px(6.));
        let looks = Looked { left: 18., ..Looked::of(signs) };
        listed(&thread.name, "thread", (route, false), looks, window, cx)
            .my(px(1.))
            .ml(px(18.))
            .py(px(4.))
            .pl(px(14.))
            .pr(px(8.))
            .gap(px(6.))
            .rounded(px(4.))
            .text_size(px(TEXT_MD))
            .when(signs.is_open, |it| it.bg(colour(colours.bg_elevated_hover)))
            .child(line)
            .child(name_of(thread.name.clone()))
            .children(count(signs.mentions, false, &thread.name, cx))
    }

    /// Everything of one category. The second is what's dragged of it, or all of it.
    fn section(
        &self,
        guild: i64,
        section: &Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Option<AnyElement>) {
        let (mut all, mut dragged): (Vec<AnyElement>, _) = (Vec::new(), None);
        let may_carry = self.may_carry(guild, cx);
        for row in &section.rows {
            // How many lines are over it: at Christmas they take turns.
            let line = self.channel(guild, row, all.len(), window, cx);
            let what = Moving::Channel(row.channel.id);
            let line = line.child(placed(&self.dragging.place(what)));
            let press = section.may_change.then(|| Self::press(what, cx));
            let line =
                line.when_some(press, |it, press| it.on_mouse_down(MouseButton::Left, press));
            if self.dragging.is_dragged(what) {
                dragged = Some(lifted(line, row.signs.is_open, cx));
                all.push(self.dragging.gap().my(px(1.)).into_any_element());
            } else {
                all.push(line.into_any_element());
            }
            let watched = row.channel.watch_party.as_ref().map(|watched| watching(watched, cx));
            all.extend(watched.map(IntoElement::into_any_element));
            if !row.channel.voice.is_empty() {
                all.push(self.talking(&row.channel, may_carry, window, cx).into_any_element());
            }
            for (thread, signs) in &row.threads {
                all.push(Self::thread(guild, thread, *signs, window, cx).into_any_element());
            }
        }
        let Some(category) = &section.category else {
            return (div().id("section").children(all).into_any_element(), dragged);
        };
        let what = Moving::Category(category.id);
        let head = Self::category(guild, category, section, window, cx);
        let press = section.may_change.then(|| Self::press(what, cx));
        let head = head
            .child(placed(&self.dragging.head(category.id)))
            .when_some(press, |it, press| it.on_mouse_down(MouseButton::Left, press));
        let whole = div().id(("section", category.id.unsigned_abs())).child(head).children(all);
        let whole = whole.child(placed(&self.dragging.place(what)));
        if self.dragging.is_dragged(what) {
            let gap = self.dragging.gap().mt(px(16.)).into_any_element();
            return (gap, Some(lifted(whole, false, cx)));
        }
        (whole.mt(px(16.)).into_any_element(), dragged)
    }
}

impl Row {
    /// How many are in a voice channel of how many can be.
    fn limit(&self, cx: &App) -> Option<Stateful<Div>> {
        let limit = self.channel.user_limit.filter(|limit| *limit > 0)?;
        let colours = cx.side_colours();
        let count = self.channel.voice.len();
        let is_full = count as u64 >= limit;
        let shade = if is_full { colours.warning } else { colours.fg_muted };
        let limit = div()
            .id("limit")
            .flex_none()
            .ml_auto()
            .px(px(4.))
            .rounded(px(4.))
            .bg(colour(colours.bg_subtle))
            .text_size(px(11.))
            .font_features(tabular())
            .text_color(colour(shade))
            .tooltip(tip(cx.t_count("guilds.sidebar.userLimit", limit, &[])))
            .child(text(format!("{count:02}/{limit:02}")));
        Some(limit)
    }
}

/// How one of the list looks.
#[derive(Clone, Copy)]
struct Looked {
    signs: Signs,
    is_faded: bool,
    /// How far it's in.
    left: f32,
}

impl Looked {
    fn of(signs: Signs) -> Self {
        Self { signs, is_faded: false, left: 0. }
    }

    /// A part of it, but not how often they're mentioned there.
    fn fading<E: Styled + InteractiveElement>(self, part: E, group: &SharedString) -> E {
        match self.is_faded {
            false => part,
            true => part.opacity(FADED.0).group_hover(group.clone(), |it| it.opacity(FADED.1)),
        }
    }
}

/// One of the list, which opens `route`, a voice channel to be in if `is_joined`, with the mark at the list's edge that it's
/// unread. `what`: a channel or a thread.
fn listed(
    name: &str,
    what: &'static str,
    (route, is_joined): (Route, bool),
    looks: Looked,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let Signs { is_open, is_unread, .. } = looks.signs;
    let colours = cx.side_colours();
    let id = match &route {
        Route::Guild { thread: Some(id), .. } | Route::Guild { channel: Some(id), .. } => *id,
        _ => 0,
    };
    let group: SharedString = format!("{what} {id}").into();
    let focus = own_focus(group.clone().into(), window, cx).tab_stop(true);
    let is_bright = is_open || is_unread;
    let (front, under) = (colour(colours.fg), colour(colours.bg_hover));
    let mark = is_unread.then(|| {
        div()
            .absolute()
            // Half of it's past the list's edge.
            .left(px(-12. - looks.left))
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .child(pip(8., (0.4, 5., 1.), cx))
    });
    div()
        .id(group.clone())
        .named_as(|| format!("{what} {name}"))
        .group(group)
        .role(Role::Link)
        .aria_label(name.to_owned())
        .aria_selected(is_open)
        .track_focus(&focus)
        .relative()
        .flex()
        .items_center()
        .text_size(px(TEXT_BODY))
        .font_weight(if is_unread { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .text_color(if is_bright { front } else { colour(colours.fg_muted) })
        .cursor_pointer()
        .hover(move |it| if is_open { it } else { it.bg(under).text_color(front) })
        .on_click(move |_, _, cx| {
            if is_joined {
                talking::join(&route, cx);
            }
            go(route.clone(), cx);
        })
        .children(mark)
        .children(ring(&focus, RADIUS_MD, 0., window, cx))
}

/// Whether a small button of a line is seen.
enum There {
    /// Only while the pointer's on the line, which is this group.
    Under(SharedString),
    Always,
    /// For what's new behind it.
    Bright,
}

/// A small one at the end of a line of the list (`.guild-sidebar-icon-button`).
fn line_button(
    (name, path): (String, &'static str),
    (label, says): (SharedString, SharedString),
    there: There,
    press: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colours = cx.side_colours();
    let id = SharedString::from(name.clone());
    let focus =
        own_focus(id.clone().into(), window, cx).tab_stop(!matches!(there, There::Under(_)));
    let over = colour(colours.fg);
    let front = if matches!(there, There::Bright) { over } else { colour(colours.fg_muted) };
    let group = id.clone();
    let sign = changing_sign_in_line(path, 12., move |it| {
        it.text_color(front).group_hover(group, move |it| it.text_color(over))
    });
    div()
        .id(id.clone())
        .named_as(|| name)
        .group(id)
        .role(Role::Button)
        .aria_label(label)
        .tooltip(tip(says))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .size(px(22.))
        .flex()
        .items_center()
        .justify_center()
        .map(|it| match there {
            There::Under(line) => it.invisible().group_hover(line, |it| it.visible()),
            There::Always | There::Bright => it,
        })
        // The line does something else.
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            press(window, cx);
        })
        .child(sign)
        .children(ring(&focus, 3., 0., window, cx))
}

fn name_of(name: String) -> Div {
    div().min_w_0().truncate().child(text(name))
}

/// That not everybody sees it, at its sign's corner.
pub fn lock(shade: Hsla, cx: &App) -> Div {
    div()
        .absolute()
        .right(px(-4.))
        .top(px(-3.))
        .p(px(1.))
        .rounded(px(2.))
        .bg(colour(cx.colours().bg_base))
        .child(sign_in_line(icon::LOCK, 0.55 * TEXT_BODY, shade))
}

pub fn sign_of(kind: ChannelType) -> &'static str {
    match kind {
        ChannelType::Voice => icon::VOLUME_HIGH,
        ChannelType::List => icon::LIST_CHECK,
        ChannelType::Doc => icon::FILE_LINES,
        ChannelType::Text | ChannelType::Category => icon::HASHTAG,
    }
}

fn muted_bell(sign: Div, cx: &App) -> Stateful<Div> {
    let says = cx.t("guilds.sidebar.muted");
    let bell = div().id("muted").flex_none().role(Role::Image).aria_label(says.clone());
    bell.tooltip(tip(says)).child(sign)
}

/// How often they're mentioned there, at its end.
fn count(mentions: u64, is_gold: bool, of: &str, cx: &App) -> Option<impl IntoElement + use<>> {
    let shown = if mentions > 99 { "99+".to_owned() } else { mentions.to_string() };
    (mentions > 0).then(|| {
        div()
            .id("mentions")
            .flex_none()
            .ml_auto()
            .aria_label(cx.t_count("guilds.sidebar.mentionCount", mentions, &[]))
            .child(
                div()
                    .named_as(|| format!("mentions in {of}"))
                    .child(badge(shown, 11., is_gold, cx)),
            )
    })
}

/// What's watched together in a voice channel.
fn watching(watched: &Watched, cx: &App) -> Div {
    const SIZE: f32 = 12.8;
    let muted = colour(cx.side_colours().fg_muted);
    let title = watched.title.clone();
    let title = title.unwrap_or_else(|| cx.t("voice.watchParty.untitled").to_string());
    let title: &[(&str, &dyn std::fmt::Display)] = &[("title", &title)];
    let says = match watched.playing {
        true => cx.t_with("voice.watchParty.sidebarPlaying", title),
        false => cx.t_with("voice.watchParty.sidebarPaused", title),
    };
    div()
        .pl(px(INSIDE))
        .pr(px(8.))
        .pb(px(2.))
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(SIZE))
        .text_color(muted)
        .child(icon(icon::CLAPPERBOARD).flex_none().size(px(SIZE)).text_color(muted))
        .child(div().min_w_0().truncate().child(text(says)))
}

impl Render for Channels {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let place = div().size_full().flex().flex_col().text_size(px(TEXT));
        let place = place.line_height(relative(1.5));
        self.follow_calling(window, cx);
        let Some((guild, sections)) = self.open(cx) else { return place };
        let head = self.head(&guild, window, cx);
        // Nothing to say before it's known what's there.
        let Some(sections) = sections else { return place };
        let is_empty = sections.iter().all(|it| it.category.is_none() && it.rows.is_empty());
        let empty = is_empty.then(|| {
            div()
                .p(px(8.))
                .text_size(px(TEXT_MD))
                .text_color(colour(cx.side_colours().fg_muted))
                .child(text(cx.t("guilds.sidebar.noChannels")))
        });
        let (all, dragged): (Vec<_>, Vec<_>) =
            sections.iter().map(|it| self.section(guild.id, it, window, cx)).unzip();
        let dragged = dragged.into_iter().flatten().next();
        let dragged = dragged.and_then(|dragged| self.over_others(dragged, cx));
        let list = div()
            .id("inside")
            .role(Role::List)
            .aria_label(cx.t("guilds.sidebar.channels"))
            .pt(dragging::OVER)
            .px(dragging::SIDE)
            .pb(dragging::UNDER)
            .children(all)
            .children(empty)
            .children(dragged)
            .children(self.covered())
            .child(Self::follow(cx));
        let list = scrolls("channels", &self.scroll, Bar::Side, list, window, cx);
        // Only where no channel or category has a menu of its own.
        let list = list.flex_1().named("channels").on_mouse_down(
            MouseButton::Right,
            move |press, window, cx| {
                show_list_menu(&guild, press.position, window, cx);
            },
        );
        place
            .child(head)
            .child(list)
            .children(self.talking.menu())
            .children(self.beside_pointer(cx))
    }
}
