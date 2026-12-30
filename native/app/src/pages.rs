//! Which page is open, for everything on screen to know, and to go to another from anywhere: `pages::go(route, cx)`.

use gpui::{App, AppContext, Context, Entity, EventEmitter, Global, SharedString};
use voicaw_client::pages::{History, Route};

use crate::look::Looks;
use crate::shell::NAME;

/// To be observed.
#[derive(Default)]
pub struct Pages {
    /// None while nobody's logged in.
    history: Option<History>,
    /// By something that going back closes.
    is_covered: bool,
}

/// Another one's open than before.
pub struct Turned;
impl EventEmitter<Turned> for Pages {}

/// What covers the page is to be closed.
pub struct Uncover;
impl EventEmitter<Uncover> for Pages {}

struct Shared(Entity<Pages>);
impl Global for Shared {}

pub fn go(route: Route, cx: &mut App) {
    Pages::of(cx).update(cx, |pages, cx| pages.go(route, cx));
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
        Self::turned(cx);
    }

    /// Nobody's to see where they were.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.history = None;
        Self::turned(cx);
    }

    fn turned(cx: &mut Context<Self>) {
        cx.emit(Turned);
        cx.notify();
    }

    fn change(&mut self, change: impl FnOnce(&mut History) -> bool, cx: &mut Context<Self>) {
        if self.history.as_mut().is_some_and(change) {
            Self::turned(cx);
        }
    }

    pub fn now(&self) -> Option<&Route> {
        self.history.as_ref().map(History::now)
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
            Some(Route::Guild { .. }) | None => NAME.into(),
        }
    }
}
