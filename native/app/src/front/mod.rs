//! What's under the title bar, by who's logged in: the app, or a page that comes before it.

mod gates;
mod login;
mod recovery_code;

use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, Focusable, FontWeight, Render, Role,
    ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px, relative,
};
use voicaw_client::pages::Route;
use voicaw_client::server::Place;
use voicaw_client::theme::TEXT_SM;

use crate::assets::icon;
use crate::bot::BotPage;
use crate::button::{Button, Kind, Size};
use crate::channel::ChannelPage;
use crate::channels::Channels;
use crate::direct::Direct;
use crate::directs::Directs;
use crate::frame::Page;
use crate::friends::FriendsPage;
use crate::group::GroupPage;
use crate::home::Home;
use crate::layout::{Layout, List, Shown};
use crate::look::Looks;
use crate::named::Named;
use crate::notices::NoRecoveryCode;
use crate::scroll::{Bar, scrolls};
use crate::session::{Sessions, State};
use crate::ui::{TEXT, colour, icon, text};
use crate::user_panel::UserPanel;

use gates::{Locked, Pending, Terms};
use login::Login;

pub struct Front {
    sessions: Entity<Sessions>,
    /// Has the keyboard while there's nothing.
    focus: FocusHandle,
    now: Option<(Which, Page)>,
}

#[derive(Clone, PartialEq)]
enum Which {
    Locked,
    NoCertificates,
    /// To which server.
    Login(Place),
    Terms,
    Pending,
    App,
}

impl Front {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let sessions = Sessions::of(cx);
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        Self { sessions, focus: cx.focus_handle(), now: None }
    }

    fn wanted(&self, cx: &App) -> Option<Which> {
        let sessions = self.sessions.read(cx);
        Some(match sessions.state() {
            State::Starting => return None,
            State::Locked { .. } => Which::Locked,
            State::NoCertificates => Which::NoCertificates,
            State::LoggedOut => Which::Login(sessions.server()?.place().clone()),
            // Known from the last time while the server doesn't answer.
            State::LoggedIn(account) if !account.has_accepted_terms => Which::Terms,
            State::LoggedIn(account) if account.is_pending => Which::Pending,
            State::LoggedIn(_) => Which::App,
        })
    }

    fn turn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.wanted(cx);
        if wanted.as_ref() == self.now.as_ref().map(|(which, _)| which) {
            return;
        }
        self.now = wanted.map(|which| {
            let page = match &which {
                Which::Locked => Page::new(cx.new(Locked::new)),
                Which::NoCertificates => Page::new(cx.new(|cx| NoCertificates(cx.focus_handle()))),
                Which::Login(_) => Page::new(cx.new(|cx| Login::new(window, cx))),
                Which::Terms => Page::new(cx.new(Terms::new)),
                Which::Pending => Page::new(cx.new(|cx| Pending::new(window, cx))),
                Which::App => {
                    let sides = Home::of(cx).map(|home| Sides {
                        directs: cx.new(|cx| Directs::new(home.clone(), cx)),
                        channels: cx.new(|cx| Channels::new(home.clone(), cx)),
                        user_panel: cx.new(|cx| UserPanel::new(home.clone(), cx)),
                        home,
                    });
                    let shows = move |route: &Route, window: &mut Window, cx: &mut App| {
                        shows(route, sides.as_ref(), window, cx)
                    };
                    Page::new(cx.new(|cx| Layout::new(shows, cx)))
                }
            };
            (which, page)
        });
        // What had the keyboard is gone.
        window.focus(&self.focus_handle(cx), cx);
    }
}

/// What stays while pages come and go.
struct Sides {
    home: Entity<Home>,
    directs: Entity<Directs>,
    channels: Entity<Channels>,
    user_panel: Entity<UserPanel>,
}

/// Every other page is empty until it's built (D5 and E in NATIVE.md).
fn shows(route: &Route, sides: Option<&Sides>, window: &mut Window, cx: &mut App) -> Shown {
    let person = match route {
        Route::Direct(person) => Some(Some(*person)),
        Route::Notes => Some(None),
        _ => None,
    };
    let page = match (person, sides) {
        (Some(person), Some(Sides { home, .. })) => {
            Page::new(cx.new(|cx| Direct::new(home.clone(), person, window, cx)))
        }
        (None, Some(Sides { home, .. })) if *route == Route::Friends => {
            Page::new(cx.new(|cx| FriendsPage::new(home.clone(), window, cx)))
        }
        (None, Some(Sides { home, .. })) if let Route::Group(id) = route => {
            Page::new(cx.new(|cx| GroupPage::new(home.clone(), id.clone(), window, cx)))
        }
        (None, Some(Sides { home, .. })) if let Route::Bot(id) = route => {
            Page::new(cx.new(|cx| BotPage::new(home.clone(), *id, window, cx)))
        }
        (None, Some(Sides { home, .. })) if let Route::Guild { guild, channel, .. } = route => {
            let of = (*guild, *channel);
            Page::new(cx.new(|cx| ChannelPage::new(home.clone(), of, window, cx)))
        }
        _ => {
            let line = route.is_direct().then(|| cx.new(NoRecoveryCode::new));
            Page::new(cx.new(|cx| Empty { focus: cx.focus_handle(), line }))
        }
    };
    let list = sides.and_then(|sides| {
        let view = match route {
            Route::Guild { .. } => sides.channels.clone().into(),
            route if route.is_direct() => sides.directs.clone().into(),
            _ => return None,
        };
        Some(List { view, foot: Some(sides.user_panel.clone().into()) })
    });
    Shown { page, list }
}

struct Empty {
    focus: FocusHandle,
    line: Option<Entity<NoRecoveryCode>>,
}

impl Focusable for Empty {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus).children(self.line.clone())
    }
}

impl Focusable for Front {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.now.as_ref().map_or_else(|| self.focus.clone(), |(_, page)| page.focus(cx))
    }
}

impl Render for Front {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.turn(window, cx);
        let view = self.now.as_ref().map(|(_, page)| page.view().clone());
        let is_empty = view.is_none();
        div().size_full().when(is_empty, |it| it.track_focus(&self.focus)).children(view)
    }
}

struct NoCertificates(FocusHandle);

impl Focusable for NoCertificates {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}

impl Render for NoCertificates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words = div().max_w(px(460.)).child(text(cx.t("native.noCertificates")));
        let words = words.id("words").role(Role::Alert).aria_label(cx.t("native.noCertificates"));
        div()
            .size_full()
            .p(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .text_center()
            .child(words)
    }
}

/// One card in the middle of the page (or from the top, scrolling, when it's higher), the bird above its title
/// (`.login-page`).
fn card(
    name: &'static str,
    title: SharedString,
    scroll: &ScrollHandle,
    inside: Div,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    const BIRD: f32 = 44.;
    let colours = cx.colours();
    let bird = icon(icon::BIRD).size(px(BIRD)).text_color(colour(colours.logo));
    let heading = div()
        .id("title")
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(title.clone())
        .mt(px(16.))
        .mb(px(16.))
        .w_full()
        .text_center()
        .text_size(px(24.))
        .line_height(relative(1.2))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text(title));
    let card = div()
        .named(name)
        .flex_none()
        .w_full()
        .max_w(px(380.))
        .m_auto()
        .pt(px(32.))
        .px(px(28.))
        .pb(px(28.))
        .border_1()
        .border_color(colour(colours.border_dark))
        .rounded(px(16.))
        .bg(colour(colours.bg_subtle))
        .text_color(colour(colours.fg))
        .text_size(px(TEXT))
        .line_height(relative(1.5))
        .flex()
        .flex_col()
        .items_center()
        .child(bird)
        .child(heading)
        .child(inside.w_full());
    let page = div()
        .id("inside")
        .size_full()
        .child(div().min_h_full().py(px(32.)).flex().flex_col().child(card));
    scrolls("card", scroll, Bar::Page, page, window, cx).size_full()
}

/// Small words under what they're about (`.register-password-hint`).
fn hint(words: SharedString, cx: &App) -> Div {
    div()
        .mt(px(-4.))
        .mb(px(12.))
        .text_size(px(TEXT_SM))
        .line_height(relative(1.5))
        .text_color(colour(cx.colours().fg_muted))
        .child(text(words))
}

/// What went wrong, read out as it comes (`.login-error`).
fn wrong(words: SharedString, cx: &App) -> AnyElement {
    let shown = div()
        .id("wrong")
        .role(Role::Alert)
        .aria_label(words.clone())
        .named("wrong")
        .text_color(colour(cx.colours().danger_text))
        .child(text(words));
    div().mb(px(16.)).child(shown).into_any_element()
}

/// Under a form: another way (`.link-button`).
fn other_way(name: &'static str, label: SharedString) -> Button {
    Button::new(name, label).kind(Kind::Underlined).size(Size::Bare).called(name)
}
