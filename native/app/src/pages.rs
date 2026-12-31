//! Which page is open, for everything on screen to know, and to go to another from anywhere: `pages::go(route, cx)`.

use gpui::{App, AppContext, Context, Entity, EventEmitter, Global, SharedString};
use voicaw_client::pages::{History, Route};

use crate::home::Home;
use crate::look::Looks;
use crate::shell::NAME;

/// To be observed.
#[derive(Default)]
pub struct Pages {
    /// None while nobody's logged in.
    history: Option<History>,
    /// By something that going back closes.
    is_covered: bool,
    /// The message somebody's to be brought to there.
    wanted: Option<(Route, i64)>,
}

/// Another one's open than before.
pub struct Turned;
impl EventEmitter<Turned> for Pages {}

/// What covers the page is to be closed.
pub struct Uncover;
impl EventEmitter<Uncover> for Pages {}

/// Somebody's to be brought to a message on the page that's open: `wanted` has it.
pub struct Wanted;
impl EventEmitter<Wanted> for Pages {}

struct Shared(Entity<Pages>);
impl Global for Shared {}

pub fn go(route: Route, cx: &mut App) {
    Pages::of(cx).update(cx, |pages, cx| pages.go(route, cx));
}

/// To where a message is.
pub fn go_to_message(route: Route, message: i64, cx: &mut App) {
    Pages::of(cx).update(cx, |pages, cx| {
        if !pages.now().is_some_and(|now| now.shows(&route)) {
            pages.go(route.clone(), cx);
        }
        pages.wanted = Some((route, message));
        cx.emit(Wanted);
    });
}

impl Pages {
    /// The one there is.
    pub fn of(cx: &mut App) -> Entity<Self> {
        if let Some(Shared(pages)) = cx.try_global() {
            return pages.clone();
        }
        let pages = cx.new(|_| Self::default());
        cx.set_global(Shared(pages.clone()));
        pages
    }

    /// Somebody's logged in.
    pub fn start(&mut self, first: Route, cx: &mut Context<Self>) {
        self.history = Some(History::new(first));
        self.turned(cx);
    }

    /// Nobody's to see where they were.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.history = None;
        self.turned(cx);
    }

    fn turned(&mut self, cx: &mut Context<Self>) {
        self.wanted = None;
        cx.emit(Turned);
        cx.notify();
    }

    fn change(&mut self, change: impl FnOnce(&mut History) -> bool, cx: &mut Context<Self>) {
        if self.history.as_mut().is_some_and(change) {
            self.turned(cx);
        }
    }

    pub fn now(&self) -> Option<&Route> {
        self.history.as_ref().map(History::now)
    }

    /// The message somebody's to be brought to in that chat. Told once.
    pub fn wanted(&mut self, chat: &Route) -> Option<i64> {
        self.wanted.take_if(|(route, _)| route.is_chat_of(chat)).map(|(_, message)| message)
    }

    /// Back, and forward.
    pub fn can_go(&self) -> (bool, bool) {
        let history = self.history.as_ref();
        let (back, forward) = history
            .map_or((false, false), |history| (history.can_go_back(), history.can_go_forward()));
        (back || self.is_covered, forward)
    }

    pub fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        self.change(|history| history.go(route), cx);
    }

    /// In the place of one that's gone.
    pub fn replace(&mut self, route: Route, cx: &mut Context<Self>) {
        self.change(|history| history.replace(route), cx);
    }

    pub fn set_covered(&mut self, is_covered: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.is_covered, is_covered) != is_covered {
            cx.notify();
        }
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.is_covered {
            return cx.emit(Uncover);
        }
        self.change(History::back, cx);
    }

    pub fn forward(&mut self, cx: &mut Context<Self>) {
        self.change(History::forward, cx);
    }

    /// Never who a chat's with: it's also what the system calls the window, which is seen in the taskbar and by whoever a
    /// screen's shared with.
    pub fn title(&self, cx: &App) -> SharedString {
        match self.now() {
            Some(Route::Friends) => cx.t("friends.title"),
            Some(Route::Notes) => cx.t("chat.notes.title"),
            Some(Route::Direct(_) | Route::Group(_) | Route::Bot(_)) => cx.t("chat.dmList.title"),
            Some(Route::Settings) => cx.t("settings.pageTitle"),
            Some(Route::Guild { guild, .. }) => {
                let home = Home::of(cx);
                let name =
                    home.and_then(|it| Some(it.read(cx).guilds().guild(*guild)?.name.clone()));
                name.map_or(NAME.into(), SharedString::from)
            }
            None => NAME.into(),
        }
    }
}
