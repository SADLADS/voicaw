//! The list beside the direct messages (`DmSidebar.jsx`): Friends and one's own notes, and under a line everybody and
//! every group and bot there's a conversation with.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, Hsla, MouseButton, ObjectFit,
    Render, Role, ScrollHandle, SharedString, Stateful, StyledImage, Window, div, img, prelude::*,
    px, relative,
};
use voicaw_client::chat::GroupRow;
use voicaw_client::chat::Trouble;
use voicaw_client::directory::Conversation;
use voicaw_client::pages::Route;
use voicaw_client::problem::Problem;
use voicaw_client::theme::{Colour, Colours, HEADER_HEIGHT, TEXT_LG, TEXT_SM, TEXT_XS, Theme};

use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{own_focus, ring};
use crate::clock::now;
use crate::conversation_menu::show_menu;
use crate::failed::Failed;
use crate::group::new_group;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::pages::{Pages, go};
use crate::presence::{
    Behind, Mark, Signed, doing_now, own_status, sign_in_line, sign_of, status_words, with_sign,
};
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{TEXT, colour, icon, text, tip, under_pointer};

const PICTURE: f32 = 32.;
const GROUP: f32 = 40.;
/// What a conversation that's muted fades to.
const FADED: f32 = 0.5;

pub struct Directs {
    home: Entity<Home>,
    pages: Entity<Pages>,
    sessions: Entity<Sessions>,
    scroll: ScrollHandle,
    /// Why there are no people, and for what trouble that is.
    failed: Option<(String, Entity<Failed>)>,
}

impl Directs {
    pub fn new(home: Entity<Home>, cx: &mut Context<Self>) -> Self {
        let (pages, sessions) = (Pages::of(cx), Sessions::of(cx));
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe(&pages, |_, _, cx| cx.notify()).detach();
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        Self { home, pages, sessions, scroll: ScrollHandle::new(), failed: None }
    }

    fn head(window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let title = cx.t("chat.dmList.title");
        div()
            .id("title")
            .named("directs-title")
            .role(Role::Heading)
            .aria_level(4)
            .aria_label(title.clone())
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .pl(px(16.))
            .pr(px(12.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(colour(cx.side_colours().border_dark))
            .text_size(px(TEXT_LG))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().truncate().child(text(title)))
            .child(new_group_button(window, cx))
    }

    /// Friends and notes, which don't scroll with the rest.
    fn own(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.side_colours();
        let now = self.pages.read(cx).now().cloned();
        let waiting = self.home.read(cx).directory().friends().incoming.len();
        let badge = (waiting > 0).then(|| {
            div().id("waiting").ml_auto().tooltip(tip(cx.t("friends.tabs.pending"))).child(badge(
                waiting.to_string(),
                12.,
                false,
                cx,
            ))
        });
        let sign = |path, size, is_open| {
            let shade = if is_open { colours.fg } else { colours.fg_muted };
            div()
                .flex_none()
                .size(px(PICTURE))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colour(colours.bg_elevated))
                .child(icon(path).size(px(size)).text_color(colour(shade)))
        };
        let is = |route: &Route| now.as_ref() == Some(route);
        let friends = sign(icon::USER_GROUP, 18., is(&Route::Friends));
        let notes = sign(icon::NOTE_STICKY, 16., is(&Route::Notes));
        let line = div().h(px(1.)).mt(px(8.)).mx(px(10.)).bg(colour(colours.border_light));
        let (friends_title, notes_title) = (cx.t("friends.title"), cx.t("chat.notes.title"));
        let mut one = |route: Route, title, sign: Div, badge: Option<Stateful<Div>>| {
            let is_open = now.as_ref() == Some(&route);
            let title: SharedString = title;
            let inside = div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(sign)
                .child(div().min_w_0().truncate().child(text(title.clone())))
                .children(badge);
            row(route, title, is_open, window, cx).child(inside)
        };
        div()
            .flex_none()
            .py(px(8.))
            .child(one(Route::Friends, friends_title, friends, badge))
            .child(one(Route::Notes, notes_title, notes, None))
            .child(line)
    }

    fn conversation(
        &self,
        of: &Conversation,
        store: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let colours = cx.side_colours();
        let muted = colour(colours.fg_muted);
        let is_faded = of.is_muted && !of.is_open;
        let seen = if is_faded { FADED } else { 1. };
        let base = colour(colours.bg_base);
        let home = self.home.clone();
        let behind = Behind {
            shade: if of.is_open { base.blend(colour(colours.accent_soft)) } else { base },
            under: (!of.is_open)
                .then(|| (group_of(&of.route), base.blend(colour(colours.bg_hover)))),
        };
        let line = |inside: AnyElement| {
            div().text_size(px(TEXT_SM)).line_height(relative(1.2)).text_color(muted).child(inside)
        };
        let title = |name: &str| div().min_w_0().truncate().child(text(name.to_owned()));
        let (name, picture, words, gap) = match &of.route {
            Route::Direct(person) => {
                let (person, there) = (*person, home.read(cx));
                let directory = there.directory();
                let name: SharedString = directory.name(person).to_owned().into();
                let profile = directory.profile(person).cloned().unwrap_or_default();
                let status = directory.status(person);
                let says = own_status(&profile, TEXT_SM, store).or_else(|| {
                    let shades = (muted, cx.side_colours().danger);
                    doing_now(person, &directory, &there.guilds(), TEXT_SM, shades, cx)
                });
                let face = there.picture(person, px(PICTURE), store);
                let face = avatar(person, profile.username, face, px(PICTURE));
                drop(directory);
                let how = Signed {
                    side: PICTURE,
                    mark: Mark::Small,
                    sign: sign_of(status, cx.side_colours()),
                    opacity: seen,
                    behind,
                };
                let words = move |cx: &mut App| {
                    let directory = home.read(cx).directory();
                    let (status, last) = (directory.status(person), directory.last_online(person));
                    status_words(status, last, cx)
                };
                let face = with_sign(face, how, words, cx);
                let words = div()
                    .child(title(&name))
                    .children(says.map(|says| line(says.into_any_element())));
                (name, face, words, 4.)
            }
            Route::Bot(conversation) => {
                let there = home.read(cx);
                let bot = there.directory().bot(*conversation)?.bot_id;
                let name: SharedString = there.directory().name(bot).to_owned().into();
                let profile = there.directory().profile(bot).cloned();
                let username = profile.map(|it| it.username).unwrap_or_default();
                let face = there.picture(bot, px(PICTURE), store);
                let face = avatar(bot, username, face, px(PICTURE));
                let face = div().flex_none().opacity(seen).child(face);
                let tag = div()
                    .id("bot")
                    .flex_none()
                    .ml(px(6.))
                    .tooltip(tip(cx.t("chat.message.botTitle")))
                    .child(bot_tag(cx.side_colours(), cx));
                let words = div().flex().items_center().child(title(&name)).child(tag);
                (name, face, words, 4.)
            }
            Route::Group(id) => {
                let there = home.read(cx);
                let directory = there.directory();
                let group = directory.group(id)?;
                let name: SharedString = directory.group_title(group, cx.language()).into();
                let count = group.members.len() as u64;
                let count = cx.t_count("guilds.invite.memberCount", count, &[]);
                let face = group_face(there, group, GROUP, base, store).opacity(seen);
                let count = text(count).into_any_element();
                (name.clone(), face, div().child(title(&name)).child(line(count)), 8.)
            }
            _ => return None,
        };
        let marks = [
            (of.is_muted, icon::BELL_SLASH, cx.t("chat.dmList.muted")),
            (of.is_pinned, icon::THUMBTACK, cx.t("chat.dmList.pinned")),
        ];
        let marks = marks.into_iter().filter(|(is_there, ..)| *is_there);
        let marks = marks.enumerate().map(|(at, (_, path, says))| {
            div()
                .id(path)
                .flex_none()
                // The first is at the row's end, apart from the name.
                .when(at == 0, |it| it.ml_auto().pl(px(6.)))
                .role(Role::Image)
                .aria_label(says.clone())
                .tooltip(tip(says))
                .child(sign_in_line(path, TEXT_XS, muted))
        });
        let words = words.min_w_0().line_height(relative(1.2)).opacity(seen);
        let inside = div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(gap))
            .child(picture)
            .child(words)
            .children(marks);
        let dot = of.has_dot().then(|| {
            div().absolute().left(px(-15.)).top_0().bottom_0().flex().items_center().child(
                div()
                    .named_as(|| format!("dot of {name}"))
                    .size(px(8.))
                    .rounded(px(4.))
                    .bg(colour(colours.unread)),
            )
        });
        let (this, what) = (self.home.clone(), of.clone());
        let row = row(of.route.clone(), name.clone(), of.is_open, window, cx);
        let row = row.on_mouse_down(MouseButton::Right, move |press, window, cx| {
            show_menu(&this, &what, name.clone(), press.position, window, cx);
        });
        Some(row.child(inside).children(dot))
    }

    /// In place of the people, if they couldn't be had.
    fn failed(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<Failed>> {
        let Some(trouble) = self.home.read(cx).trouble() else {
            self.failed = None;
            return None;
        };
        let problem = match trouble {
            // Nothing can be kept on this device.
            Trouble::Device(_) => Problem::not_saved(cx.language()),
            trouble => Problem::chat(trouble, cx.language()),
        };
        if self.failed.as_ref().is_none_or(|(text, _)| *text != problem.text) {
            let (text, home) = (problem.text.clone(), self.home.clone());
            let failed = cx.new(|cx| {
                Failed::list(problem, window, cx)
                    .title(cx.t("errors.titles.loadConversations"))
                    .on_retry(move |_, cx| home.update(cx, Home::try_again))
            });
            self.failed = Some((text, failed));
        }
        self.failed.as_ref().map(|(_, failed)| failed.clone())
    }
}

/// In the list's header: two people and a plus.
fn new_group_button(window: &mut Window, cx: &mut App) -> Stateful<Div> {
    const SIDE: f32 = 32.;
    let colours = cx.side_colours();
    let label = cx.t("chat.dmList.newGroup");
    let focus = own_focus("new-group".into(), window, cx).tab_stop(true);
    let (behind, front) = (colour(colours.bg_hover), colour(colours.fg));
    let sign = icon(icon::USER_GROUP).size(px(15. * icon::wide(icon::USER_GROUP)));
    let muted = colour(colours.fg_muted);
    let plus = div()
        .absolute()
        .right(px(2.))
        .top_0()
        .text_size(px(13.))
        .line_height(relative(1.2))
        .font_weight(FontWeight::BOLD)
        .child("+");
    div()
        .id("new-group")
        .named("new-group")
        .group("new-group")
        .role(Role::Button)
        .aria_label(label.clone())
        .tooltip(tip(label))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .ml_auto()
        .size(px(SIDE))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(muted)
        .hover(move |it| it.bg(behind).text_color(front))
        .cursor_pointer()
        .on_click(|_, window, cx| new_group(window, cx))
        .child(sign.text_color(muted).group_hover("new-group", move |it| it.text_color(front)))
        .child(plus)
        .children(ring(&focus, 6., 0., window, cx))
}

/// What the parts of a row know by that the pointer's on it.
fn group_of(route: &Route) -> SharedString {
    format!("{route:?}").into()
}

/// One of the list, which opens `route`.
fn row(
    route: Route,
    name: SharedString,
    is_open: bool,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colours = cx.side_colours();
    let group = group_of(&route);
    let focus = own_focus(group.clone().into(), window, cx).tab_stop(true);
    let under = colour(colours.bg_hover);
    div()
        .id(group.clone())
        .named_as(|| format!("row {name}"))
        .group(group)
        .role(Role::Link)
        .aria_label(name.clone())
        .aria_selected(is_open)
        .track_focus(&focus)
        .relative()
        .mx(px(10.))
        .p(px(8.))
        .border_1()
        .border_color(colour(colours.bg_base))
        .rounded(px(8.))
        .flex()
        .items_center()
        .cursor_pointer()
        .map(|it| match is_open {
            true => it.bg(colour(colours.accent_soft)),
            false => it.hover(move |it| it.bg(under)),
        })
        .on_click(move |_: &ClickEvent, _, cx| go(route.clone(), cx))
        .child(under_pointer())
        .children(ring(&focus, 8., 1., window, cx))
}

/// Its own picture, or those of two others who are in it, each with a line of `base` round it.
pub fn group_face(home: &Home, group: &GroupRow, side: f32, base: Hsla, store: &str) -> Div {
    let place = div().relative().flex_none().size(px(side));
    if let Some(picture) = home.group_picture(&group.id, px(side)) {
        return place
            .child(img(picture).size(px(side)).rounded_full().object_fit(ObjectFit::Cover));
    }
    let directory = home.directory();
    let others = group.members.iter().filter(|member| member.id != directory.me());
    let round = (side * 0.7).round();
    place.children(others.take(2).enumerate().map(|(at, member)| {
        let side = px(round - 4.);
        let username = directory.profile(member.id).map(|it| it.username.clone());
        let face = home.picture(member.id, side, store);
        let face = avatar(member.id, username.unwrap_or_default(), face, side);
        let ring = div().absolute().size(px(round)).p(px(2.)).rounded_full().bg(base);
        let ring = if at == 0 { ring.left_0().top_0() } else { ring.right_0().bottom_0() };
        ring.child(face)
    }))
}

/// How many of something want attention (`.friends-badge`, `.mention-badge`). `is_gold`: every other one is, at Christmas.
pub fn badge(count: impl Into<SharedString>, size: f32, is_gold: bool, cx: &App) -> Div {
    let colours = cx.side_colours();
    let is_gold = is_gold && cx.theme() == Theme::Christmas;
    let shade = if is_gold { Colour(0x2a1c_02ff) } else { colours.on_mention_badge };
    let place = div()
        .relative()
        .min_w(px(18.))
        .h(px(18.))
        .px(px(5.))
        .rounded(px(9.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(colour(shade))
        .text_size(px(size))
        .font_weight(FontWeight::BOLD);
    let words = text(count);
    match cx.theme() {
        // A ball, and its cap over it.
        Theme::Christmas => {
            let ball = if is_gold { icon::BAUBLE_GOLD } else { icon::BAUBLE };
            // As wide as what it says, so not always round.
            let ball = img(ball).absolute().left_0().top(px(-4.)).w_full().h(px(22.));
            let ball = ball.object_fit(ObjectFit::Fill);
            place.child(ball).child(div().relative().child(words))
        }
        _ => place.bg(colour(colours.mention_badge)).child(words),
    }
}

/// After a bot's name.
pub fn bot_tag(colours: &Colours, cx: &App) -> Div {
    tag(cx.t("chat.message.botTag"), colours)
}

pub fn tag(words: SharedString, colours: &Colours) -> Div {
    div()
        .px(px(4.))
        .rounded(px(3.))
        .bg(colour(colours.accent))
        .text_color(colour(colours.on_accent))
        .text_size(px(10.))
        .line_height(px(15.))
        .font_weight(FontWeight::BOLD)
        .child(text(words))
}

impl Render for Directs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.sessions.read(cx).config().s3_endpoint.clone();
        let failed = self.failed(window, cx);
        let conversations = self.home.read(cx).directory().conversations(now() / 1000);
        let rows: Vec<_> = conversations
            .iter()
            .filter_map(|one| self.conversation(one, &store, window, cx))
            .collect();
        let rows = div()
            .id("inside")
            .role(Role::List)
            .aria_label(cx.t("chat.dmList.title"))
            .flex()
            .flex_col()
            .children(failed)
            .children(rows)
            // Under what fades above whoever's logged in. Not padding: the toolkit scrolls to that of an empty list.
            .child(div().flex_none().h(px(10.)));
        let rows = scrolls("conversations", &self.scroll, Bar::Side, rows, window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .child(Self::head(window, cx))
            .child(self.own(window, cx))
            .child(rows.flex_1())
    }
}
