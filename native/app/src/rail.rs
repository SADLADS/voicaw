//! The narrow strip down the left (`Sidebar.jsx`): the bird, which goes to the direct messages, and under it the guilds.

mod dragging;
mod guilds;

use std::time::{Duration, Instant};

use gpui::{
    App, BoxShadow, Context, Div, ElementId, Entity, Hsla, Render, Role, ScrollHandle,
    SharedString, Transformation, Window, div, img, pattern_slash, prelude::*, px, rgb, size,
};
use voicaw_client::directory::Unread;
use voicaw_client::pages::Route;
use voicaw_client::theme::{DURATION_BASE, DURATION_FAST, HEADER_HEIGHT, RADIUS_LG, Theme};

use crate::assets::icon;
use crate::avatar::cornered;
use crate::button::{own_focus, ring};
use crate::clock::now;
use crate::directs::{badge, group_face};
use crate::guild_dialogs::add_guild;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::pages::{Pages, go};
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{Moves, colour, ease, falls, icon, moving, tip};

use dragging::Dragging;

pub const WIDTH: f32 = 72.;

const TURNS: Moves = Moves { lasts: Duration::from_millis(280), ease: [0.45, 0.05, 0.55, 0.95] };
/// Of a guild's corners.
const FACE_MOVES: Moves =
    Moves { lasts: Duration::from_millis(DURATION_FAST as u64), ease: [0.23, 1., 0.32, 1.] };
const POPS: Duration = Duration::from_millis(160);

pub struct Rail {
    pages: Entity<Pages>,
    /// None in an example without anybody.
    home: Option<Entity<Home>>,
    sessions: Entity<Sessions>,
    popped: Option<Instant>,
    scroll: ScrollHandle,
    dragging: Dragging,
}

impl Rail {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (pages, home, sessions) = (Pages::of(cx), Home::of(cx), Sessions::of(cx));
        cx.observe(&pages, |_, _, cx| cx.notify()).detach();
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        if let Some(home) = &home {
            cx.observe(home, |_, _, cx| cx.notify()).detach();
        }
        Self {
            pages,
            home,
            sessions,
            popped: None,
            scroll: ScrollHandle::new(),
            dragging: Dragging::default(),
        }
    }

    /// It looks to the left where the server can't read what's written, and to the right everywhere else.
    fn bird(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let route = self.pages.read(cx).now();
        let is_open = route.is_some_and(Route::is_direct);
        let is_turned = !route.is_some_and(Route::is_encrypted);
        // As if round its own middle, seen from the front.
        let turned = moving("turn", if is_turned { 1. } else { 0. }, TURNS, window, cx);
        let across = (turned * std::f32::consts::PI).cos();
        let popped = match self.popped.map(|since| since.elapsed().div_duration_f32(POPS)) {
            Some(gone) if gone < 1. && !cx.reduce_motion() => {
                window.request_animation_frame();
                let there = ease([0., 0., 0.58, 1.], gone);
                1. + 0.12 * (1. - (2. * there - 1.).abs())
            }
            _ => 1.,
        };
        // With room above it for what it wears.
        let (side, down) = match cx.theme() {
            Theme::Christmas => (38., 4.),
            Theme::Halloween => (34., 7.),
            _ => (38., 0.),
        };
        let focus = own_focus("bird".into(), window, cx).tab_stop(true);
        let label = cx.t("app.sidebar.directMessages");
        let bird = div()
            .id("bird")
            .named("bird")
            .role(Role::Link)
            .aria_label(label.clone())
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .top(px(down))
            .size(px(side))
            .cursor_pointer()
            .on_click(cx.listener(|rail, _, _, cx| {
                rail.popped = Some(Instant::now());
                if !rail.pages.read(cx).now().is_some_and(Route::is_direct)
                    && let Some(home) = &rail.home
                {
                    home.update(cx, Home::go_to_direct);
                }
                cx.notify();
            }))
            .child(
                icon(icon::BIRD)
                    .size_full()
                    .text_color(colour(cx.side_colours().logo))
                    .with_transformation(Transformation::scale(size(across * popped, popped))),
            )
            .children(hat(cx.theme(), side, across, popped))
            .children(ring(&focus, side / 4., 0., window, cx));
        let home = self.home.as_ref().map(|home| home.read(cx));
        let has_news = home.is_some_and(|home| home.directory().has_news(now() / 1000));
        let under = under("bird-item", window, cx);
        let is_under = *under.read(cx) && !self.dragging.is_going_on();
        let marked = Marked { is_unread: has_news, is_open, is_under };
        item("bird-item", Some(marked), &under, window, cx)
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .items_center()
            .child(bird)
    }

    /// A chat with something unread in it, which this opens: whoever wrote the newest, or the group. `at`: which it is, from
    /// the top.
    fn unread(
        &self,
        of: &Unread,
        at: usize,
        home: &Entity<Home>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        const SIDE: f32 = 48.;
        const MOVES: Moves = Moves {
            lasts: Duration::from_millis(DURATION_FAST as u64),
            ease: [0.23, 1., 0.32, 1.],
        };
        let key =
            |what: &str| ElementId::from(SharedString::from(format!("{what} {:?}", of.route)));
        let under = window.use_keyed_state(key("under"), cx, |_, _| false);
        let is_under = *under.read(cx);
        let corner = if is_under { RADIUS_LG } else { SIDE / 2. };
        let corner = moving(key("corner"), corner, MOVES, window, cx);
        let focus = own_focus(key("focus"), window, cx).tab_stop(true);
        let colours = cx.side_colours();
        let (rail, store) = (colour(colours.bg_rail), &self.sessions.read(cx).config().s3_endpoint);
        let there = home.read(cx);
        let directory = there.directory();
        let name = directory.name(of.from);
        let (title, label, face, is_two) = match &of.route {
            Route::Group(id) => {
                let group = directory.group(id)?;
                let title = directory.group_title(group, cx.language());
                let face = group_face(there, group, SIDE, rail, store).into_any_element();
                let is_two = directory.group_picture(id).is_none();
                let label =
                    cx.t_with("app.sidebar.unreadInGroup", &[("name", &name), ("group", &title)]);
                (title, label, face, is_two)
            }
            _ => {
                let username = directory.profile(of.from).map(|it| it.username.clone());
                let face = there.picture(of.from, px(SIDE), store);
                let username = username.unwrap_or_default();
                let face = cornered(of.from, username, face, px(SIDE), px(corner));
                let label = cx.t_with("app.sidebar.unreadFrom", &[("name", &name)]);
                (name.to_owned(), label, face, false)
            }
        };
        let behind = if is_under { colours.bg_elevated_hover } else { colours.bg_elevated };
        let count = if of.count > 9 { "9+".into() } else { of.count.to_string() };
        let count = div()
            .id("count")
            .aria_label(cx.t_count("app.sidebar.unreadCount", of.count, &[]))
            .map(|it| corner_sign(it, rail))
            .child(badge(count, 11., at.is_multiple_of(2), cx));
        let route = of.route.clone();
        let picture = div()
            .id(key("unread"))
            .named_as(|| format!("unread {title}"))
            .role(Role::Link)
            .aria_label(label.clone())
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .size(px(SIDE))
            .rounded(px(corner))
            .when(!is_two, |it| it.bg(colour(behind)))
            .cursor_pointer()
            .on_hover(move |now, _, cx| {
                under.update(cx, |under, cx| {
                    *under = *now;
                    cx.notify();
                });
            })
            .on_click(move |_, _, cx| go(route.clone(), cx))
            .child(face)
            .children(ring(&focus, corner, 0., window, cx));
        let place = div().relative().flex_none().w_full().my(px(8.)).flex().justify_center();
        Some(place.child(picture).child(count))
    }

    fn all_unread(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(home) = self.home.clone() else { return Vec::new() };
        let all = home.read(cx).directory().unread_chats(now() / 1000);
        let all = all.iter().enumerate();
        all.filter_map(|(at, one)| self.unread(one, at, &home, window, cx)).collect()
    }
}

/// It goes over the bird, a little past it, and turns with it. `side`: the bird's.
fn hat(theme: Theme, side: f32, across: f32, popped: f32) -> Option<impl IntoElement> {
    // In the bird's own widths: how far it goes from the bird's middle to the left, right and up, and its height.
    let (front, behind, left, right, up, height) = match theme {
        Theme::Christmas => {
            (icon::HAT_CHRISTMAS, icon::HAT_CHRISTMAS_TURNED, 0.5, 0.6144, 0.6812, 1.1525)
        }
        Theme::Halloween => {
            (icon::HAT_HALLOWEEN, icon::HAT_HALLOWEEN_TURNED, 0.5, 0.5, 0.8595, 1.3308)
        }
        _ => return None,
    };
    let (path, left, right) =
        if across < 0. { (behind, right, left) } else { (front, left, right) };
    let wide = side * popped * across.abs();
    let tall = side * popped;
    Some(
        img(path)
            .absolute()
            .left(px(side / 2. - left * wide))
            .top(px(side / 2. - up * tall))
            .w(px((left + right) * wide))
            .h(px(height * tall))
            .object_fit(gpui::ObjectFit::Fill),
    )
}

/// At a picture's lower corner, cut out of the rail round it.
fn corner_sign<E: Styled>(sign: E, rail: Hsla) -> E {
    sign.absolute().right(px(6.)).bottom(px(-3.)).p(px(3.)).rounded(px(12.)).bg(rail)
}

/// Whether the pointer's over an [`item`].
fn under(id: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> Entity<bool> {
    window.use_keyed_state(ElementId::NamedInteger(id.into(), 0), cx, |_, _| false)
}

/// What the mark beside it says.
#[derive(Clone, Copy)]
struct Marked {
    is_unread: bool,
    is_open: bool,
    is_under: bool,
}

/// One of the rail's, with the mark at its left that says it has something new or is open, and grows under the pointer. `is`: None
/// without a mark.
fn item(
    id: impl Into<SharedString>,
    is: Option<Marked>,
    under: &Entity<bool>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<Div> {
    let id = id.into();
    let under = under.clone();
    div()
        .id(id.clone())
        .relative()
        .w_full()
        .flex()
        .justify_center()
        .on_hover(move |now, _, cx| {
            under.update(cx, |under, cx| {
                *under = *now;
                cx.notify();
            });
        })
        .children(is.map(|is| mark(&id, is, window, cx)))
}

fn mark(
    id: &SharedString,
    Marked { is_unread, is_open, is_under }: Marked,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    const MOVES: Moves =
        Moves { lasts: Duration::from_millis(DURATION_BASE as u64), ease: [0.23, 1., 0.32, 1.] };
    let long = match (is_open, is_under) {
        (true, _) => 40.,
        (false, true) => 20.,
        (false, false) => 8.,
    };
    let is_there = is_open || is_under || is_unread;
    let height = moving(ElementId::NamedInteger(id.clone(), 1), long, MOVES, window, cx);
    let shown =
        moving(ElementId::NamedInteger(id.clone(), 2), f32::from(is_there), MOVES, window, cx);
    let glow = match (is_open, is_under) {
        (true, _) => (0.5, 8., 2.),
        (false, true) => (0.45, 6., 1.),
        (false, false) => (0.4, 5., 1.),
    };
    // Half of it's past the window's edge.
    let mark = pip(height, glow, cx);
    div()
        .absolute()
        .left(px(-4.))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .opacity(shown)
        .child(mark)
}

impl Rail {
    /// To make a guild, or join one.
    fn add(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, label) = ("add-guild", cx.t("app.sidebar.addGuild"));
        let focus = own_focus(id.into(), window, cx).tab_stop(true);
        let under = under(id, window, cx);
        let is_under = *under.read(cx) && !self.dragging.is_going_on();
        let (colours, corner) = (cx.side_colours(), if is_under { RADIUS_LG } else { 16. });
        let corner = moving((id, 9_u32), corner, FACE_MOVES, window, cx);
        let (front, behind) = match is_under {
            true => (colours.on_accent, colours.success),
            false => (colours.online, colours.bg_elevated),
        };
        let face = div()
            .id("add")
            .named("add-guild")
            .role(Role::Button)
            .aria_label(label.clone())
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .size(px(48.))
            .rounded(px(corner))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(colour(behind))
            .on_click(|_, window, cx| add_guild(window, cx))
            .child(icon(icon::PLUS).size(px(19.2)).text_color(colour(front)))
            .children(ring(&focus, corner, 0., window, cx));
        item(id, None, &under, window, cx).flex_none().my(px(8.)).child(face)
    }
}

impl Render for Rail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let unread = self.all_unread(window, cx);
        let all = div().id("inside").flex().flex_col();
        let all = all.child(self.bird(window, cx)).children(unread).pb(px(2.));
        let all = all.children(self.guilds(window, cx));
        let all = all.children(self.home.is_some().then(|| self.add(window, cx)));
        let all = all.child(Self::follow(cx));
        scrolls("rail", &self.scroll, Bar::Hidden, all, window, cx)
            .role(Role::Navigation)
            .aria_label(cx.t("app.sidebar.guilds"))
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .bg(colour(cx.side_colours().bg_rail))
    }
}

/// What says that something's new or open, half of which is to be cut off. `glow`: at Christmas, how strong, how wide and how far.
pub fn pip(height: f32, (glow, blur, spread): (f32, f32, f32), cx: &App) -> Div {
    let colours = cx.side_colours();
    let mark = div().w(px(8.)).h(px(height)).rounded(px(4.));
    match cx.theme() {
        // A candy cane.
        Theme::Christmas => {
            const STRIPE: f32 = 3. * std::f32::consts::SQRT_2;
            let red = rgb(0xe0474f);
            let shadow = falls(colours.shadow, 0., blur);
            let color = Hsla::from(red).opacity(glow);
            mark.bg(rgb(0xffffff))
                .shadow(vec![BoxShadow { color, spread_radius: px(spread), ..shadow }])
                .child(div().size_full().rounded(px(4.)).bg(pattern_slash(red, STRIPE, STRIPE)))
        }
        // Candy corn.
        Theme::Halloween => mark
            .flex()
            .flex_col()
            .child(div().h(px(0.3 * height)).rounded_t(px(4.)).bg(colour(colours.fg)))
            .child(div().h(px(0.34 * height)).bg(colour(colours.unread)))
            .child(div().flex_1().rounded_b(px(4.)).bg(colour(colours.accent))),
        _ => mark.bg(colour(colours.unread)),
    }
}
