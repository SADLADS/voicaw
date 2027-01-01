//! What there is to change about a guild, a page each, with a list of them beside it (`guild/GuildSettingsDialog.jsx`).

use gpui::{
    AnyElement, AnyView, App, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, Render, Role, ScrollHandle, SharedString, Stateful, Window, div,
    prelude::*, px, relative,
};
use voicaw_client::guilds::{Guild, Layout};
use voicaw_client::permissions::Permissions;
use voicaw_client::server::{Failure, Server};
use voicaw_client::theme::{RADIUS_MD, TEXT_MD, TEXT_SM};

use self::roles::Roles;
use crate::button::{own_focus, ring};
use crate::dialog::{self, Dialog};
use crate::form_dialog::hint;
use crate::guild_dialogs::closes_without;
use crate::guild_icon::{Look, guild_icon};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::scroll::{self, Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{colour, text, tip, trouble};

mod bans;
mod deleting;
mod invites;
mod joins;
mod overview;
mod roles;
mod vanity;

/// How large it is at the most, and its list.
const SIZE: (f32, f32) = (920., 720.);
const LIST: f32 = 200.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Overview,
    Roles,
    Invites,
    Bans,
    Delete,
}

/// What's over some of them. None: a line.
type Group = (Option<&'static str>, Vec<Page>);

impl Page {
    fn name(self) -> &'static str {
        match self {
            Self::Overview => "guildAdmin.channelDialog.tabs.overview",
            Self::Roles => "guildAdmin.guildSettings.tabs.roles",
            Self::Invites => "guildAdmin.guildSettings.tabs.invites",
            Self::Bans => "guildAdmin.guildSettings.tabs.bans",
            Self::Delete => "guildAdmin.guildSettings.delete",
        }
    }
}

/// Those somebody may open. A group with nothing in it isn't there.
fn groups(mine: Permissions, is_owner: bool) -> Vec<Group> {
    let may = |what, page| mine.has(what).then_some(page);
    let guild = [
        may(Permissions::MANAGE_GUILD, Page::Overview),
        may(Permissions::MANAGE_ROLES, Page::Roles),
        may(Permissions::MANAGE_GUILD, Page::Invites),
    ];
    let moderation = [may(Permissions::BAN_MEMBERS, Page::Bans)];
    let end = [is_owner.then_some(Page::Delete)];
    let all = [
        (Some("guildAdmin.guildSettings.groups.guild"), guild.as_slice()),
        (Some("guildAdmin.guildSettings.groups.moderation"), moderation.as_slice()),
        (None, end.as_slice()),
    ];
    let those = all.map(|(name, pages)| (name, pages.iter().flatten().copied().collect()));
    those.into_iter().filter(|(_, pages): &Group| !pages.is_empty()).collect()
}

/// Whether there's anything for them in it.
pub fn may_open(mine: Permissions) -> bool {
    !groups(mine, false).is_empty()
}

struct GuildSettings {
    guild: i64,
    /// None: they may change nothing.
    open: Option<(Page, AnyView)>,
    /// The same, if it's that one: its buttons stay where they are.
    roles: Option<Entity<Roles>>,
    scrolls: [ScrollHandle; 2],
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for GuildSettings {}

impl Focusable for GuildSettings {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

pub fn open(guild: i64, window: &mut Window, cx: &mut App) {
    let Some(home) = Home::of(cx) else { return };
    let title = cx.t("guildAdmin.guildSettings.title");
    let inside = cx.new(|cx| {
        closes_without(&home, move |home| home.guilds().guild(guild).is_some(), cx);
        // What they may change can be less, or more, at any time.
        cx.observe_in(&home, window, |this: &mut GuildSettings, _, window, cx| {
            this.check(window, cx);
            cx.notify();
        })
        .detach();
        let scrolls = [ScrollHandle::new(), ScrollHandle::new()];
        let mut this =
            GuildSettings { guild, open: None, roles: None, scrolls, focus: cx.focus_handle() };
        this.check(window, cx);
        this
    });
    let dialog = cx.new(|cx| Dialog::new(title, inside, cx).width(SIZE.0).height(SIZE.1));
    dialog::open(dialog, window, cx);
}

impl GuildSettings {
    fn groups(&self, cx: &App) -> Vec<Group> {
        let (guild, layout, me) = match about(self.guild, cx) {
            Some(about) => about,
            None => return Vec::new(),
        };
        groups(layout.my_permissions, guild.owner == me)
    }

    /// The first page there is, unless one's open that they may still see.
    fn check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pages: Vec<_> = self.groups(cx).into_iter().flat_map(|(_, pages)| pages).collect();
        if self.open.as_ref().is_some_and(|(page, _)| pages.contains(page)) {
            return;
        }
        self.open = None;
        if let Some(page) = pages.first() {
            self.go(*page, window, cx);
        }
    }

    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let guild = self.guild;
        self.roles = (page == Page::Roles).then(|| cx.new(|cx| Roles::new(guild, window, cx)));
        if let Some(roles) = &self.roles {
            cx.observe(roles, |_, _, cx| cx.notify()).detach();
        }
        let view: AnyView = match page {
            Page::Overview => cx.new(|cx| overview::Overview::new(guild, window, cx)).into(),
            Page::Roles => match &self.roles {
                Some(roles) => roles.clone().into(),
                None => return,
            },
            Page::Invites => cx.new(|cx| invites::Invites::new(guild, window, cx)).into(),
            Page::Bans => cx.new(|cx| bans::Bans::new(guild, cx)).into(),
            Page::Delete => cx.new(|cx| deleting::Deleting::new(guild, window, cx)).into(),
        };
        self.open = Some((page, view));
        self.scrolls[1].set_offset(gpui::Point::default());
        cx.notify();
    }

    /// `.settings-nav-item`.
    fn item(&self, page: Page, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_open = self.open.as_ref().is_some_and(|(open, _)| *open == page);
        let colours = cx.colours();
        let focus = own_focus(page.name().into(), window, cx).tab_stop(true);
        let (fg, under) = (colour(colours.fg), colour(colours.bg_hover));
        let front = match page {
            Page::Delete => colour(colours.danger_text),
            _ if is_open => fg,
            _ => colour(colours.fg_muted),
        };
        let name = cx.t(page.name());
        div()
            .id(page.name())
            .named_as(|| format!("settings {name}"))
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_selected(is_open)
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .min_h(px(34.))
            .py(px(6.))
            .px(px(10.))
            .rounded(px(RADIUS_MD))
            .text_size(px(TEXT_MD))
            .font_weight(FontWeight::MEDIUM)
            .text_color(front)
            .cursor_pointer()
            .map(|it| match is_open {
                true => it.bg(colour(colours.bg_elevated_hover)),
                false => it.hover(move |it| it.bg(under).text_color(fg)),
            })
            .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)))
            .child(text(name))
            .children(ring(&focus, RADIUS_MD, 0., window, cx))
    }

    fn list(
        &self,
        guild: &Guild,
        groups: Vec<Group>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let colours = cx.colours();
        let (line, muted) = (colour(colours.border_dark), colour(colours.fg_muted));
        let name = SharedString::from(guild.name.clone());
        let about = div()
            .id("settings-of")
            .tooltip(tip(name.clone()))
            .flex()
            .items_center()
            .gap(px(8.))
            .pt(px(8.))
            .px(px(10.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icon(guild, (24., 8., 10.), cx))
            .child(div().min_w_0().truncate().child(text(name)));
        let groups = groups.into_iter().map(|(title, pages)| {
            let over = title.map(|title| {
                div()
                    .pt(px(16.))
                    .px(px(10.))
                    .pb(px(6.))
                    .text_size(px(TEXT_SM))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(muted)
                    .child(text(cx.t(title)))
            });
            let pages: Vec<_> = pages.into_iter().map(|page| self.item(page, window, cx)).collect();
            div()
                .when(title.is_none(), |it| {
                    it.mt(px(12.)).pt(px(12.)).border_t_1().border_color(line)
                })
                .children(over)
                .children(pages)
        });
        let groups: Vec<_> = groups.collect();
        let inside = div().id("list").pt(px(8.)).px(px(10.)).pb(px(16.));
        let inside = inside.child(about).children(groups);
        let list = scrolls("settings-list", &self.scrolls[0], Bar::Page, inside, window, cx);
        div()
            .flex_none()
            .w(px(LIST))
            .border_r_1()
            .border_color(line)
            // The dialog's corner.
            .rounded_bl(px(15.))
            .bg(colour(colours.bg_base))
            .child(list.size_full())
    }

    fn page(&self, page: Page, view: AnyView, window: &mut Window, cx: &mut App) -> Div {
        let title = div()
            .named("settings-title")
            .mb(px(16.))
            .text_size(px(18.))
            .line_height(relative(1.2))
            .font_weight(FontWeight::SEMIBOLD)
            .when(page == Page::Delete, |it| it.text_color(colour(cx.colours().danger_text)))
            .child(text(cx.t(page.name())));
        let inside = div().id("page").pt(px(20.)).px(px(24.)).pb(px(24.)).child(title).child(view);
        let inside = scrolls("settings-page", &self.scrolls[1], Bar::Page, inside, window, cx);
        let bar = self
            .roles
            .clone()
            .and_then(|roles| roles.update(cx, |roles, cx| roles.bar(window, cx)));
        // At its very end there's the page's own room under it.
        let scroll = &self.scrolls[1];
        let left = scroll.max_offset().y + scroll.offset().y;
        let under = (px(24.) - left).clamp(px(0.), px(24.));
        let beside = if scroll.max_offset().y > px(0.) { scroll::BAR } else { 0. };
        let bar = bar.map(|bar| {
            let at = div().absolute().bottom(under).left(px(24.)).right(px(24. + beside));
            at.child(bar)
        });
        let page = div().named("settings-page").relative().flex_1().min_w_0();
        page.child(inside.size_full()).children(bar)
    }
}

impl Render for GuildSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = colour(cx.colours().border_dark);
        let frame = div()
            .track_focus(&self.focus)
            .flex_1()
            .min_h_0()
            .mt(px(12.))
            .border_t_1()
            .border_color(line);
        let guild = about(self.guild, cx).map(|(guild, ..)| guild);
        match (guild, self.open.clone()) {
            (Some(guild), Some((page, view))) => {
                let groups = self.groups(cx);
                frame
                    .flex()
                    .child(self.list(&guild, groups, window, cx))
                    .child(self.page(page, view, window, cx))
            }
            _ => {
                let none = hint(cx.t("guildAdmin.guildSettings.noPermission"), cx);
                frame.child(div().named("settings-none").py(px(16.)).px(px(24.)).child(none))
            }
        }
    }
}

/// The guild, what's in it, and who they are.
fn about(guild: i64, cx: &App) -> Option<(Guild, Layout, i64)> {
    let home = Home::of(cx)?;
    let home = home.read(cx);
    let guilds = home.guilds();
    Some((guilds.guild(guild)?.clone(), guilds.layout(guild)?.clone(), home.directory().me()))
}

/// Its picture in a dialog: how large, its corner, and its letters.
fn icon(guild: &Guild, (side, corner, letters): (f32, f32, f32), cx: &mut App) -> AnyElement {
    let colours = cx.colours();
    let shades = (colour(colours.on_accent), colour(colours.accent));
    let sessions = Sessions::of(cx);
    let store = &sessions.read(cx).config().s3_endpoint;
    guild_icon(guild, Look { side, corner, letters, shades }, store)
}

/// Asks the server, and `then` does something with its answer, or with why there's none.
fn ask<V: 'static, T: 'static, F: Future<Output = Result<T, Failure>> + 'static>(
    ask: impl FnOnce(Server) -> F,
    then: impl FnOnce(&mut V, Result<T, SharedString>, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
    let asking = ask(server);
    cx.spawn(async move |this, cx| {
        let answer = asking.await;
        // It may have been closed meanwhile.
        let _ = this.update(cx, |this, cx| {
            let answer = answer.map_err(|why| why.text(cx.language(), None).into());
            then(this, answer, cx);
            cx.notify();
        });
    })
    .detach();
}

/// What came of the last change.
#[derive(Default)]
struct Came(Option<Result<SharedString, SharedString>>);

impl Came {
    fn draw(&self, cx: &App) -> Option<AnyElement> {
        Some(match self.0.clone()? {
            Ok(words) => div()
                .named("settings-done")
                .mt(px(8.))
                .mb(px(16.))
                .text_color(colour(cx.colours().online))
                .child(text(words))
                .into_any_element(),
            Err(why) => trouble(why, cx).mb(px(16.)).into_any_element(),
        })
    }
}

/// What's asked for when a page opens: on its way, there, or why it isn't.
type Asked<T> = Option<Result<T, SharedString>>;

/// What's said in place of it, until it's there.
fn until_there<'a, T>(asked: &'a Asked<T>, cx: &App) -> Result<&'a T, AnyElement> {
    match asked {
        Some(Ok(it)) => Ok(it),
        Some(Err(why)) => Err(trouble(why.clone(), cx).into_any_element()),
        None => Err(hint(cx.t("common.loading"), cx)),
    }
}

/// Over a part of a page.
fn heading(words: SharedString) -> Div {
    let heading = div().mb(px(8.)).line_height(relative(1.2)).font_weight(FontWeight::SEMIBOLD);
    heading.child(text(words))
}

/// A part of a page that comes after another.
fn next_part(cx: &App) -> Div {
    let line = colour(cx.colours().border_dark);
    div().mt(px(20.)).pt(px(16.)).border_t_1().border_color(line)
}

/// A line of a list (`.guild-settings-list li`).
fn line() -> Div {
    div().flex().items_center().gap(px(10.)).py(px(6.))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(mine: Permissions, is_owner: bool) -> Vec<Page> {
        groups(mine, is_owner).into_iter().flat_map(|(_, pages)| pages).collect()
    }

    #[test]
    fn has_the_pages_they_may_open() {
        let all = [Page::Overview, Page::Roles, Page::Invites, Page::Bans, Page::Delete];
        let owners = Permissions::of(&[
            Permissions::MANAGE_GUILD,
            Permissions::MANAGE_ROLES,
            Permissions::BAN_MEMBERS,
        ]);
        assert_eq!(pages(owners, true), all);
        assert_eq!(pages(Permissions::MANAGE_GUILD, false), [Page::Overview, Page::Invites]);
        assert_eq!(groups(Permissions::BAN_MEMBERS, false).len(), 1);
        assert_eq!(pages(Permissions::SEND_MESSAGES, false), []);
        assert!(may_open(Permissions::BAN_MEMBERS) && !may_open(Permissions::EVERYONE));
    }
}
