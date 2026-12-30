//! What the readers of documents have in common (`PdfReader.jsx`, `EpubReader.jsx`), over all of the window under its
//! title bar: fetching the file, the bar over it, its contents beside it, and where it was left.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle,
    FontWeight, Role, ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px,
};
use tokio::sync::watch;
use voicaw_client::attachment::{Address, Failed as NotHere, Store, Stored};
use voicaw_client::problem::{Problem, Sort};
use voicaw_client::reading::{Mark, Reading, name_of};
use voicaw_client::theme::{HEADER_HEIGHT, RADIUS_MD, RADIUS_SM};

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::failed::Failed;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::ui::{TEXT, colour, ease_out, icon, text, tip, under_pointer};

/// Where it is, is kept once nothing's moved for this long.
pub const KEEP_AFTER: Duration = Duration::from_millis(400);
/// How wide the contents are.
pub const CONTENTS: f32 = 360.;
/// How much closer to the right each part is than the one it's in.
const UNDER: f32 = 12.;
const COMES: Duration = Duration::from_millis(120);

/// Something that reads a file.
pub trait Reads: Sized + 'static {
    /// How much of it is here, from 0 to 1.
    fn is_coming(&mut self, at: f32, cx: &mut Context<Self>);
    fn is_here(&mut self, file: Vec<u8>, window: &mut Window, cx: &mut Context<Self>);
    fn has_failed(&mut self, failed: Entity<Failed>, cx: &mut Context<Self>);
}

pub fn fetch<V: Reads>(of: Arc<Address>, window: &Window, cx: &mut Context<V>) {
    let (told, mut hears) = watch::channel(0.);
    let coming = cx.background_spawn(async move {
        let store = Store::get().ok_or(NotHere::Network)?;
        store.whole_told(Stored::File(of), told).await
    });
    cx.spawn_in(window, async move |this, cx| {
        while hears.changed().await.is_ok() {
            let now = *hears.borrow_and_update();
            // Closed: it isn't fetched any more.
            if this.update(cx, |this, cx| this.is_coming(now, cx)).is_err() {
                return;
            }
        }
        let file = coming.await;
        let _ = this.update_in(cx, |this, window, cx| match file {
            Ok(file) => this.is_here(file, window, cx),
            Err(failed) => {
                let (sort, words) = match failed {
                    NotHere::Network => (Sort::Unreachable, "errors.text.offline"),
                    _ => (Sort::Broken, "errors.text.unknown"),
                };
                let problem = Problem { sort, ..Problem::new(cx.t(words)) };
                fail(this, "media.attachment.downloadFailed", problem, window, cx);
            }
        });
    })
    .detach();
}

pub fn fail<V: Reads>(
    this: &mut V,
    title: &'static str,
    problem: Problem,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let title = cx.t(title);
    this.has_failed(cx.new(|cx| Failed::pane(problem, window, cx).title(title)), cx);
}

/// Where it's kept how far somebody was, and as what. None: it isn't.
pub struct Left(Option<(Arc<Reading>, String)>);

impl Left {
    pub fn new(of: &Address, cx: &App) -> Self {
        let home = Home::of(cx);
        let reading = home.and_then(|home| Some(home.read(cx).chats()?.reading.clone()));
        // One that isn't sent yet has no name there.
        let known = name_of(&of.url).filter(|_| of.here.is_none()).map(str::to_owned);
        Self(reading.zip(known))
    }

    pub fn find(&self) -> Option<Mark> {
        self.0.as_ref().and_then(|(reading, name)| reading.find(name))
    }

    pub fn leave(&self, mark: Mark, cx: &App) {
        if let Some((reading, name)) = &self.0 {
            reading.leave(name, mark);
            let reading = reading.clone();
            // Without room on the disk it opens at its start.
            cx.background_spawn(async move { drop(reading.keep()) }).detach();
        }
    }
}

/// A button of the bar.
pub struct Tool {
    id: &'static str,
    sign: &'static str,
    label: SharedString,
    is_on: bool,
    is_disabled: bool,
    focus: Option<FocusHandle>,
}

impl Tool {
    pub fn new(id: &'static str, sign: &'static str, label: SharedString) -> Self {
        Self { id, sign, label, is_on: false, is_disabled: false, focus: None }
    }

    pub fn on(mut self, is_on: bool) -> Self {
        self.is_on = is_on;
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    pub fn draw(
        self,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let focus = self.focus.unwrap_or_else(|| own_focus(self.id.into(), window, cx));
        let focus = focus.tab_stop(!self.is_disabled);
        let is_reached = focus.is_focused(window) && window.last_input_was_keyboard();
        let (front, behind) = (colour(cx.colours().fg), colour(cx.colours().bg_hover));
        div()
            .id(self.id)
            .named(self.id)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .aria_selected(self.is_on)
            .tooltip(tip(self.label))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(40.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(RADIUS_MD))
            .when(is_reached || self.is_on, |it| it.bg(behind))
            .map(|it| match self.is_disabled {
                true => it.opacity(0.4),
                false => it.hover(|it| it.bg(behind)).cursor_pointer().on_click(press),
            })
            .child(icon(self.sign).size(px(17. * icon::wide(self.sign))).text_color(front))
            .children(ring(&focus, RADIUS_MD, 0., window, cx))
    }
}

/// On one line.
pub fn name(name: &SharedString) -> Stateful<Div> {
    div()
        .id("document-name")
        .min_w_0()
        .truncate()
        .font_weight(FontWeight::SEMIBOLD)
        .tooltip(tip(name.clone()))
        .child(text(name.clone()))
}

pub fn bar(close: impl IntoElement, name: impl IntoElement, actions: Option<Div>, cx: &App) -> Div {
    let colours = cx.colours();
    div()
        .flex_none()
        .w_full()
        .h(px(HEADER_HEIGHT))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(colour(colours.border_light))
        .bg(colour(colours.bg_elevated))
        .child(close)
        .child(name)
        .children(actions)
}

/// In the middle of where it's going to be. `coming`: how much of it is here, from 0 to 1.
pub fn status(opening: &'static str, coming: Option<f32>, cx: &App) -> Div {
    let words = match coming.filter(|at| *at > 0. && *at < 1.) {
        Some(at) => {
            let percent = (at * 100.).floor();
            cx.t_with("media.attachment.downloading", &[("percent", &percent)])
        }
        None => cx.t(opening),
    };
    let words = div()
        .id("reader-status")
        .role(Role::Status)
        .aria_label(words.clone())
        .p(px(24.))
        .text_color(colour(cx.colours().fg_muted))
        .child(text(words));
    div().size_full().flex().items_center().justify_center().child(words)
}

/// Over the right side. `words`: what they're called, and what closes them.
pub fn contents(
    words: (&'static str, &'static str),
    rows: Vec<AnyElement>,
    closes: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colours = cx.colours();
    let (name, label) = (cx.t(words.0), cx.t(words.1));
    let focus = own_focus("close-contents".into(), window, cx).tab_stop(true);
    let close = div()
        .id("close-contents")
        .named("close-contents")
        .role(Role::Button)
        .aria_label(label.clone())
        .tooltip(tip(label))
        .track_focus(&focus)
        .relative()
        .size(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS_MD))
        .hover(|it| it.bg(colour(colours.bg_hover)))
        .cursor_pointer()
        .on_click(closes)
        .child(icon(icon::XMARK).size(px(TEXT)).text_color(colour(colours.fg)))
        .children(ring(&focus, RADIUS_MD, 0., window, cx));
    let title = div()
        .flex_none()
        .py(px(8.))
        .pl(px(16.))
        .pr(px(8.))
        .flex()
        .items_center()
        .justify_between()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text(name.clone()))
        .child(close);
    let scroll =
        window.use_keyed_state("contents-scroll", cx, |_, _| ScrollHandle::new()).read(cx).clone();
    let inside = div().id("headings").px(px(8.)).pb(px(12.)).children(rows);
    let list = scrolls("contents-list", &scroll, Bar::Page, inside, window, cx);
    div()
        .id("contents-panel")
        .named("contents-panel")
        .role(Role::Navigation)
        .aria_label(name)
        .absolute()
        .top_0()
        .right_0()
        .h_full()
        .w(px(CONTENTS))
        .max_w_full()
        .occlude()
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(colour(colours.border_light))
        .bg(colour(colours.popup))
        .child(title)
        .child(list.flex_1())
}

/// One of the contents.
pub struct Entry {
    /// Its row.
    pub at: usize,
    /// How many it's in.
    pub depth: usize,
    pub title: SharedString,
    /// It's where they are.
    pub is_current: bool,
}

impl Entry {
    /// `press`: None if it leads nowhere.
    pub fn draw(
        self,
        press: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let colours = cx.colours();
        let Self { at, depth, title, is_current } = self;
        let row = div().px(px(10.)).py(px(7.)).rounded(px(RADIUS_SM));
        let row = match press {
            None => row.text_color(colour(colours.fg_muted)).child(text(title)).into_any_element(),
            Some(press) => {
                let focus = own_focus(("heading", at).into(), window, cx).tab_stop(true);
                row.id(("heading", at))
                    .named_as(|| format!("heading {title}"))
                    .role(Role::Button)
                    .aria_label(title.clone())
                    .aria_selected(is_current)
                    .track_focus(&focus)
                    .relative()
                    .when(is_current, |it| {
                        it.bg(colour(colours.accent_soft)).text_color(colour(colours.accent_text))
                    })
                    .when(!is_current, |it| it.hover(|it| it.bg(colour(colours.bg_hover))))
                    .cursor_pointer()
                    .on_click(press)
                    .child(under_pointer())
                    .child(text(title))
                    .children(ring(&focus, RADIUS_SM, 0., window, cx))
                    .into_any_element()
            }
        };
        div().pl(px(UNDER * depth as f32)).child(row).into_any_element()
    }
}

/// All of a reader, with what it's to do with keys.
pub fn whole(id: &'static str, name: SharedString, focus: &FocusHandle, cx: &App) -> Stateful<Div> {
    let colours = cx.colours();
    div()
        .id(id)
        .named(id)
        .role(Role::Dialog)
        .aria_label(name)
        .track_focus(focus)
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .flex_col()
        .bg(colour(colours.bg_base))
        .text_color(colour(colours.fg))
}

pub fn comes(whole: Stateful<Div>) -> impl IntoElement {
    let slowly = Animation::new(COMES).with_easing(ease_out);
    whole.with_animation("reader-comes", slowly, |it, done| it.opacity(done))
}
