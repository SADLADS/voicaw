//! Whoever's logged in, under the list (`UserPanel.jsx`): their picture, name and what they say of themselves, or how
//! they're connected, and the way to Settings.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, Context, DismissEvent, Entity, FocusHandle, Focusable, FontWeight, Pixels, Render,
    Role, Transformation, Window, div, prelude::*, px, radians, relative,
};
use voicaw_client::pages::Route;
use voicaw_client::server::Socket;
use voicaw_client::theme::{DOCK_HEIGHT, DOCK_INSET, RADIUS_LG, RADIUS_MD, TEXT_MD, TEXT_SM};

use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{own_focus, ring};
use crate::calling::bar::Bar;
use crate::calling::controls::{Size, toggles};
use crate::connection::Connection;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::pages::{Pages, go};
use crate::presence::{Behind, Mark, Sign, Signed, own_status, with_sign};
use crate::session::Sessions;
use crate::ui::{Moves, colour, icon, moving, placed, text, tip};
use crate::user_menu::UserMenu;

const PICTURE: f32 = 36.;
/// The gear, under the pointer.
const TURNS: Moves = Moves { lasts: Duration::from_millis(300), ease: [0.25, 0.1, 0.25, 1.] };

pub struct UserPanel {
    home: Entity<Home>,
    pages: Entity<Pages>,
    sessions: Entity<Sessions>,
    connection: Entity<Connection>,
    /// The pointer's on the gear.
    is_on_gear: bool,
    /// Where they are, which opens their menu.
    place: Rc<Cell<Bounds<Pixels>>>,
    menu: Option<Entity<UserMenu>>,
    /// The call. Once there can be any.
    bar: Option<Entity<Bar>>,
    /// Of what opens it.
    focus: FocusHandle,
}

impl UserPanel {
    pub fn new(home: Entity<Home>, cx: &mut Context<Self>) -> Self {
        let (pages, sessions, connection) = (Pages::of(cx), Sessions::of(cx), Connection::of(cx));
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe(&pages, |_, _, cx| cx.notify()).detach();
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        cx.observe(&connection, |_, _, cx| cx.notify()).detach();
        Self {
            home,
            pages,
            sessions,
            connection,
            is_on_gear: false,
            place: Rc::default(),
            menu: None,
            bar: None,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// Opens it, or closes the one that's open.
    fn toggle_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            return self.close_menu(window, cx);
        }
        let (home, place) = (self.home.clone(), self.place.clone());
        let menu = cx.new(|cx| UserMenu::new(home, place, window, cx));
        cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.close_menu(window, cx);
        })
        .detach();
        window.focus(&menu.focus_handle(cx), cx);
        self.menu = Some(menu);
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        if menu.focus_handle(cx).contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    fn me(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colours = cx.side_colours();
        let store = self.sessions.read(cx).config().s3_endpoint.clone();
        let home = self.home.read(cx);
        let me = home.directory().me();
        let profile = home.directory().profile(me).cloned().unwrap_or_default();
        let (shade, says) = match self.connection.read(cx).socket() {
            Socket::Online => (colours.online, cx.t("app.connection.online")),
            Socket::Connecting | Socket::Waiting { .. } => {
                (colours.warning, cx.t("app.connection.connecting"))
            }
            Socket::Off => (colours.border_light, cx.t("app.connection.offline")),
        };
        let is_online = matches!(self.connection.read(cx).socket(), Socket::Online);
        let own = own_status(&profile, TEXT_SM, &store).filter(|_| is_online);
        let state = own.unwrap_or_else(|| {
            div().text_size(px(TEXT_SM)).child(div().truncate().child(text(says.clone())))
        });
        let face = home.picture(me, px(PICTURE), &store);
        let name = profile.name().to_owned();
        let face = avatar(me, profile.username, face, px(PICTURE));
        let (is_open, lit) = (self.menu.is_some(), colour(colours.bg_elevated_hover));
        let under = if is_open { lit } else { colour(colours.bg_subtle) };
        let behind = Behind { shade: under, under: Some(("me".into(), lit)) };
        let how = Signed {
            side: PICTURE,
            mark: Mark::Large,
            sign: Sign::Shape(shade),
            opacity: 1.,
            behind,
        };
        let face = with_sign(face, how, move |_| says.clone(), cx);
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .line_height(relative(1.25))
            .child(
                div()
                    .truncate()
                    .text_size(px(TEXT_MD))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(name)),
            )
            .child(state.text_color(colour(colours.fg_muted)));
        let says = cx.t("app.userMenu.yourAccount");
        let focus = self.focus.clone();
        div()
            .id("me")
            .group("me")
            .named("me")
            .role(Role::Button)
            .aria_label(says.clone())
            .aria_expanded(is_open)
            .tooltip(tip(says))
            .track_focus(&focus)
            .relative()
            .flex_1()
            .min_w_0()
            .my(px(-4.))
            .ml(px(-6.))
            .py(px(4.))
            .px(px(6.))
            .rounded(px(RADIUS_MD))
            .cursor_pointer()
            .when(is_open, |it| it.bg(lit))
            .hover(|it| it.bg(lit))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_menu(window, cx)))
            .child(placed(&self.place))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(face)
            .child(words)
            .children(ring(&focus, RADIUS_MD, 0., window, cx))
    }

    fn gear(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colours = cx.side_colours();
        let is_open = self.pages.read(cx).now() == Some(&Route::Settings);
        let turned = if self.is_on_gear { 1. } else { 0. };
        let turned = moving("gear-turns", turned, TURNS, window, cx);
        let turned = Transformation::rotate(radians(turned * std::f32::consts::FRAC_PI_4));
        let focus = own_focus("settings".into(), window, cx).tab_stop(true);
        let is_lit = is_open || self.is_on_gear;
        let label = cx.t("common.settings");
        div()
            .id("settings")
            .named("settings")
            .role(Role::Link)
            .aria_label(label.clone())
            .aria_selected(is_open)
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(32.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(self.is_on_gear, |it| it.bg(colour(colours.bg_elevated_hover)))
            .when(is_open, |it| it.bg(colour(colours.accent_soft)))
            .on_hover(cx.listener(|this, is_on, _, cx| {
                this.is_on_gear = *is_on;
                cx.notify();
            }))
            .on_click(|_, _, cx| go(Route::Settings, cx))
            .child(
                icon(icon::GEAR)
                    .size(px(17.))
                    .text_color(colour(if is_lit { colours.fg } else { colours.fg_muted }))
                    .with_transformation(turned),
            )
            .children(ring(&focus, 6., 0., window, cx))
    }
}

impl Render for UserPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.bar.is_none()
            && let Some(calling) = self.home.read(cx).calling().cloned()
        {
            cx.observe(&calling, |_, _, cx| cx.notify()).detach();
            let home = self.home.clone();
            self.bar = Some(cx.new(|cx| Bar::new(home, calling, window, cx)));
        }
        let bar = self.bar.clone().filter(|bar| bar.read(cx).is_shown(cx));
        let has_calls = self.sessions.read(cx).config().has_calls;
        let toggles = has_calls.then(|| toggles(Size::Small, window, cx));
        let colours = cx.side_colours();
        let card = div()
            .id("user-panel")
            .named("user-panel")
            .role(Role::Group)
            .aria_label(cx.t("app.userPanel.you"))
            .min_h(px(DOCK_HEIGHT))
            .mx(px(DOCK_INSET))
            .mb(px(DOCK_INSET))
            .py(px(6.))
            .pl(px(10.))
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS_LG))
            // One card with the call's.
            .when(bar.is_some(), |it| it.rounded_t(px(0.)))
            .bg(colour(colours.bg_subtle))
            .text_color(colour(colours.fg))
            .child(self.me(window, cx))
            .children(toggles.into_iter().flatten())
            .child(self.gear(window, cx));
        div().w_full().children(bar).child(card).children(self.menu.clone())
    }
}
