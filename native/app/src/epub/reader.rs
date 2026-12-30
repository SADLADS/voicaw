//! The reader of a book, over all of the window under its title bar: its bar, its contents, going from chapter to
//! chapter, and where it was left.

use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ClickEvent, Context, DismissEvent, Div, Entity,
    EventEmitter, FocusHandle, Focusable, KeyDownEvent, Pixels, Render, SharedString, Task, Window,
    canvas, div, point, prelude::*, px, size,
};
use voicaw_client::attachment::Address;
use voicaw_client::book::{Book, Entry, Link};
use voicaw_client::problem::Problem;
use voicaw_client::reading::Mark;
use voicaw_client::theme::TEXT_SM;

use super::laying::collect;
use super::page::{Drawn, Goal, Page, pager_width};
use super::pictures::{Shared, natural};
use crate::assets::icon;
use crate::button::{Button, Kind};
use crate::failed::Failed;
use crate::form::open_link;
use crate::frame::{Over, keep_inside, open_over};
use crate::look::Looks;
use crate::named::Named;
use crate::reader::{self, KEEP_AFTER, Left, Reads, Tool};
use crate::scroll::{Bar, Place, Scrolled, around};
use crate::selecting::selectable;
use crate::ui::{TEXT, colour, text};
use crate::voice::tabular;

/// How far an arrow key goes, and how much of what's seen a page is.
const STEP: f32 = 60.;
const PAGE: f32 = 0.9;

struct Open {
    book: Shared,
    title: Option<SharedString>,
    author: Option<SharedString>,
    contents: Rc<Vec<Entry>>,
    count: usize,
    /// The chapter that's wanted: the page is still the one before until this is made.
    chapter: usize,
    page: Option<Page>,
    /// That chapter can't be shown.
    is_broken: bool,
    making: Option<Task<()>>,
}

enum State {
    /// How much of it is here, from 0 to 1.
    Coming(f32),
    Opening,
    Failed(Entity<Failed>),
    Open(Box<Open>),
}

pub struct BookReader {
    name: SharedString,
    state: State,
    place: Place,
    left: Left,
    /// Where it was when that was last looked at.
    was: (usize, Pixels),
    keeping: Option<Task<()>>,
    shows_contents: bool,
    focus: FocusHandle,
    close: FocusHandle,
    /// What's under the page.
    pager: FocusHandle,
}

impl EventEmitter<DismissEvent> for BookReader {}

impl Focusable for BookReader {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.close.clone()
    }
}

impl Over for BookReader {
    fn own_focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn is_page(&self) -> bool {
        true
    }
}

impl Reads for BookReader {
    fn is_coming(&mut self, at: f32, cx: &mut Context<Self>) {
        self.state = State::Coming(at);
        cx.notify();
    }

    fn is_here(&mut self, file: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        self.state = State::Opening;
        cx.notify();
        let opening = cx.background_spawn(async move {
            let mut book = Book::open(Cursor::new(file)).ok().filter(|book| book.chapters() > 0)?;
            let contents = book.contents();
            Some((book, contents))
        });
        cx.spawn_in(window, async move |this, cx| {
            let opened = opening.await;
            let _ = this.update_in(cx, |this, window, cx| match opened {
                Some((book, contents)) => this.show(book, contents, cx),
                None => {
                    let problem = Problem::new(cx.t("media.epub.cantOpen"));
                    reader::fail(this, "media.epub.cantOpenTitle", problem, window, cx);
                }
            });
        })
        .detach();
    }

    fn has_failed(&mut self, failed: Entity<Failed>, cx: &mut Context<Self>) {
        self.state = State::Failed(failed);
        cx.notify();
    }
}

pub fn open(of: &Arc<Address>, name: SharedString, window: &mut Window, cx: &mut App) {
    let reader = cx.new(|cx| {
        cx.on_release(|this: &mut BookReader, cx| this.keep(cx)).detach();
        reader::fetch(of.clone(), window, cx);
        BookReader {
            name,
            state: State::Coming(0.),
            place: Place::default(),
            left: Left::new(of, cx),
            was: (usize::MAX, px(0.)),
            keeping: None,
            shows_contents: false,
            focus: cx.focus_handle(),
            close: cx.focus_handle(),
            pager: cx.focus_handle(),
        }
    });
    open_over(reader, window, cx);
}

impl BookReader {
    fn open(&self) -> Option<&Open> {
        if let State::Open(open) = &self.state { Some(open) } else { None }
    }

    fn open_mut(&mut self) -> Option<&mut Open> {
        if let State::Open(open) = &mut self.state { Some(open) } else { None }
    }

    pub fn page(&self) -> Option<&Page> {
        self.open()?.page.as_ref()
    }

    pub fn page_mut(&mut self) -> Option<&mut Page> {
        self.open_mut()?.page.as_mut()
    }

    fn show(&mut self, book: Book<Cursor<Vec<u8>>>, contents: Vec<Entry>, cx: &mut Context<Self>) {
        let count = book.chapters();
        let (chapter, down) = match self.left.find() {
            Some(Mark::Book { chapter, down }) if chapter < count => (chapter, down),
            _ => (0, 0.),
        };
        let own = |text: Option<&str>| text.map(|text| SharedString::from(text.to_owned()));
        self.state = State::Open(Box::new(Open {
            title: own(book.title()),
            author: own(book.author()),
            book: Shared::new(book),
            contents: Rc::new(contents),
            count,
            chapter,
            page: None,
            is_broken: false,
            making: None,
        }));
        self.make(chapter, Goal::Down(down), cx);
    }

    /// Makes a chapter, which is shown once it's there.
    fn make(&mut self, chapter: usize, goal: Goal, cx: &mut Context<Self>) {
        let size = TEXT * cx.settings().book_text.times();
        let Some(open) = self.open_mut() else { return };
        open.chapter = chapter;
        let book = open.book.clone();
        let of = book.clone();
        let making = cx.background_spawn(async move {
            let made = of.get().chapter(chapter, size).ok()?;
            let (mut lines, mut pictures) = (Vec::new(), Vec::new());
            collect(&made.flow, "", &mut lines, &mut pictures);
            let natural = pictures.iter().map(|it| natural(&of, &it.source)).collect();
            Some((made, natural))
        });
        open.making = Some(cx.spawn(async move |this, cx| {
            let made = making.await;
            let _ = this.update(cx, |this, cx| {
                let Some(open) = this.open_mut() else { return };
                open.is_broken = made.is_none();
                open.page = made
                    .map(|(made, natural)| Page::new(chapter, made, natural, book, size, goal, cx));
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// `name`: what in it. Its start if that's empty.
    fn go_to(&mut self, chapter: usize, name: &str, cx: &mut Context<Self>) {
        let Some(open) = self.open_mut().filter(|open| chapter < open.count) else { return };
        let goal = Goal::Name(name.to_owned());
        let is_here = open.chapter == chapter;
        match open.page.as_mut().filter(|page| is_here && page.number == chapter) {
            Some(page) => page.go_to(goal),
            None => self.make(chapter, goal, cx),
        }
        self.shows_contents = false;
        cx.notify();
    }

    /// The one before (-1) or after (1).
    fn turn(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(to) = self.open().and_then(|open| open.chapter.checked_add_signed(by)) {
            self.go_to(to, "", cx);
        }
    }

    pub fn follow(&mut self, link: &Link, cx: &mut Context<Self>) {
        match link {
            Link::Place(chapter, name) => self.go_to(*chapter, name, cx),
            Link::Web(address) => open_link(address, cx),
        }
    }

    fn resize(&mut self, is_bigger: bool, cx: &mut Context<Self>) {
        let now = cx.settings().book_text;
        let Some(size) = (if is_bigger { now.bigger() } else { now.smaller() }) else { return };
        cx.change_settings(|it| it.book_text = size);
        if let Some(open) = self.open() {
            let (chapter, page) = (open.chapter, open.page.as_ref());
            let goal = page.filter(|page| page.number == chapter).map(Page::now);
            self.make(chapter, goal.unwrap_or(Goal::Down(0.)), cx);
        }
    }

    fn keep(&mut self, cx: &mut App) {
        if let Some(page) = self.page() {
            let mark = Mark::Book { chapter: page.number, down: page.down(&self.place) };
            self.left.leave(mark, cx);
        }
    }

    fn scroll(&mut self, by: f32, cx: &mut Context<Self>) {
        self.place.clone().scroll_by(px(by), cx);
        cx.notify();
    }

    /// To its start (0) or its end (1), though it isn't known yet how far that is.
    fn go_down(&mut self, down: f64, cx: &mut Context<Self>) {
        if let Some(page) = self.page_mut() {
            page.go_to(Goal::Down(down));
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        if held.control || held.alt || held.platform {
            return;
        }
        let page = f32::from(self.place.get().seen) * PAGE;
        match event.keystroke.key.as_str() {
            "escape" if self.shows_contents => {
                self.shows_contents = false;
                cx.notify();
            }
            "escape" => cx.emit(DismissEvent),
            "tab" => {
                keep_inside(&self.focus, held.shift, window, cx);
                if self.pager.contains_focused(window, cx) {
                    // It may be further down than what's seen.
                    self.go_down(1., cx);
                }
            }
            "left" => self.turn(-1, cx),
            "right" => self.turn(1, cx),
            "up" => self.scroll(-STEP, cx),
            "down" => self.scroll(STEP, cx),
            "pageup" => self.scroll(-page, cx),
            "pagedown" => self.scroll(page, cx),
            "space" => self.scroll(if held.shift { -page } else { page }, cx),
            "home" => self.go_down(0., cx),
            "end" => self.go_down(1., cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    // ------------------------------------------------------------ drawing it

    fn bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let closes = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(DismissEvent));
        let close = Tool::new("close-book", icon::XMARK, cx.t("media.epub.close"));
        let close = close.focus(&self.close).draw(closes, window, cx);
        let author = self.open().and_then(|open| open.author.clone());
        let name = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(reader::name(&self.title(cx)))
            .children(author.map(|author| {
                div()
                    .truncate()
                    .text_size(px(TEXT_SM))
                    .text_color(colour(cx.colours().fg_muted))
                    .child(text(author))
            }));
        let bar = reader::bar(close, name, self.actions(window, cx), cx);
        keeps_space(bar)
    }

    fn title(&self, cx: &App) -> SharedString {
        let own = self.open().and_then(|open| open.title.clone());
        own.or_else(|| Some(self.name.clone()).filter(|name| !name.is_empty()))
            .unwrap_or_else(|| cx.t("media.epub.untitled"))
    }

    fn actions(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let has_contents = !self.open()?.contents.is_empty();
        let size = cx.settings().book_text;
        let less = cx.listener(|this, _: &ClickEvent, _, cx| this.resize(false, cx));
        let more = cx.listener(|this, _: &ClickEvent, _, cx| this.resize(true, cx));
        let smaller = Tool::new("smaller", icon::MINUS, cx.t("media.epub.smaller"));
        let bigger = Tool::new("bigger", icon::PLUS, cx.t("media.epub.bigger"));
        let contents = has_contents.then(|| {
            let press = cx.listener(|this, _: &ClickEvent, _, cx| {
                this.shows_contents = !this.shows_contents;
                cx.notify();
            });
            let tool = Tool::new("contents", icon::LIST_UL, cx.t("media.epub.contents"));
            tool.on(self.shows_contents).draw(press, window, cx)
        });
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(smaller.disabled(size.smaller().is_none()).draw(less, window, cx))
                .child(bigger.disabled(size.bigger().is_none()).draw(more, window, cx))
                .children(contents),
        )
    }

    fn contents(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let open = self.open().filter(|_| self.shows_contents)?;
        let mut rows = Vec::new();
        self.entries(&open.contents.clone(), 0, &mut rows, window, cx);
        let closes = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.shows_contents = false;
            cx.notify();
        });
        let words = ("media.epub.contents", "media.epub.closeContents");
        let panel = reader::contents(words, rows, closes, window, cx);
        Some(keeps_space(div().absolute().inset_0().child(panel)))
    }

    fn entries(
        &self,
        all: &[Entry],
        depth: usize,
        rows: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for entry in all {
            let title = match entry.chapter {
                Some(chapter) if entry.label.is_empty() => self.number(chapter, cx),
                _ => entry.label.clone().into(),
            };
            let press = entry.chapter.map(|chapter| {
                let place = entry.place.clone();
                cx.listener(move |this, _: &ClickEvent, _, cx| this.go_to(chapter, &place, cx))
            });
            let is_current =
                entry.chapter.is_some() && entry.chapter == self.open().map(|it| it.chapter);
            let row = reader::Entry { at: rows.len(), depth, title, is_current };
            rows.push(row.draw(press, window, cx));
            self.entries(&entry.under, depth + 1, rows, window, cx);
        }
    }

    /// "Chapter 2 of 9".
    fn number(&self, chapter: usize, cx: &App) -> SharedString {
        let total = self.open().map_or(0, |open| open.count);
        let number = chapter + 1;
        cx.t_with("media.epub.chapterOf", &[("number", &number), ("total", &total)])
    }

    /// Under the page: to the chapters beside it.
    fn pager(&self, open: &Open, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let (is_first, is_last) = (open.chapter == 0, open.chapter + 1 >= open.count);
        let turn = |by| cx.listener(move |this, _: &ClickEvent, _, cx| this.turn(by, cx));
        let previous = Button::new("previous", cx.t("media.epub.previous"))
            .kind(Kind::Secondary)
            .icon(icon::CHEVRON_LEFT)
            .called("previous")
            .disabled(is_first)
            .on_press(turn(-1));
        let next = Button::new("next", cx.t("media.epub.next"))
            .kind(Kind::Secondary)
            .icon_after(icon::CHEVRON_RIGHT)
            .called("next")
            .disabled(is_last)
            .on_press(turn(1));
        let number = self.number(open.chapter, cx);
        let number = div()
            .named_as(|| format!("at {number}"))
            .font_features(tabular())
            .text_size(px(13.))
            .text_color(colour(colours.fg_muted))
            .child(text(number));
        // One that does nothing keeps nothing.
        let row = div()
            .track_focus(&self.pager)
            .w_full()
            .pt(px(16.))
            .border_t_1()
            .border_color(colour(colours.border_light))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(if is_first {
                div().child(previous)
            } else {
                keeps_space(div().child(previous))
            })
            .child(number)
            .child(if is_last { div().child(next) } else { keeps_space(div().child(next)) });
        row.into_any_element()
    }

    /// All that's seen in `bounds`, laid out there.
    fn arrange(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Drawn {
        let place = self.place.clone();
        let Some(open) = self.open() else { return Drawn::new() };
        let mut pager = self.pager(open, cx);
        let width = pager_width(bounds).width;
        let room = size(AvailableSpace::Definite(width), AvailableSpace::MinContent);
        let high = pager.layout_as_root(room, window, cx).height;
        let failed = open.is_broken.then(|| cx.t("media.epub.chapterFailed"));
        let muted = colour(cx.colours().fg_muted);
        let Some(open) = self.open_mut() else { return Drawn::new() };
        let (mut drawn, top) = match (&mut open.page, failed) {
            (Some(page), _) => page.draw(bounds, high.into(), &place, window, cx),
            (None, Some(words)) => {
                place.set(Default::default());
                let status = div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .named("chapter-failed")
                    .text_color(muted)
                    .child(text(words));
                let area = Bounds::new(
                    bounds.origin + point(px(0.), px(24.)),
                    size(bounds.size.width, px(72.)),
                );
                (vec![(area, status.into_any_element())], area.bottom() + px(32.))
            }
            // It isn't there yet.
            (None, None) => return Drawn::new(),
        };
        let left = bounds.left() + (bounds.size.width - width) / 2.;
        drawn.push((Bounds::new(point(left, top), size(width, high)), pager));
        let now = (open.page.as_ref().map_or(usize::MAX, |page| page.number), place.get().at);
        if std::mem::replace(&mut self.was, now) != now {
            self.keeping = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(KEEP_AFTER).await;
                let _ = this.update(cx, |this, cx| this.keep(cx));
            }));
        }
        drawn
    }

    fn body(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let page = canvas(
            move |bounds, window, cx| {
                let mut drawn = this.update(cx, |this, cx| this.arrange(bounds, window, cx));
                for (at, element) in &mut drawn {
                    element.prepaint_as_root(at.origin, at.size.into(), window, cx);
                }
                drawn
            },
            |_, mut drawn, window, cx| {
                drawn.iter_mut().for_each(|(_, element)| element.paint(window, cx));
            },
        )
        .size_full();
        let page = match self.page().map(|page| page.selection.clone()) {
            Some(selection) => selectable(&selection, page.into_any_element(), cx),
            None => div().child(page),
        };
        // Before what scrolls it, which has other keys for that.
        let page = page.size_full().overflow_hidden().on_key_down(cx.listener(Self::key));
        around("chapter", &self.place, Bar::Page, page, window, cx).size_full().into_any_element()
    }
}

/// Space is a button's that has the keyboard, and doesn't scroll.
fn keeps_space(buttons: Div) -> Div {
    buttons.on_key_down(|event: &KeyDownEvent, _, cx| {
        if event.keystroke.key == "space" {
            cx.stop_propagation();
        }
    })
}

impl Render for BookReader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let opening = "media.epub.opening";
        let body = match &self.state {
            State::Coming(at) => reader::status(opening, Some(*at), cx).into_any_element(),
            State::Opening => reader::status(opening, None, cx).into_any_element(),
            State::Failed(failed) => failed.clone().into_any_element(),
            State::Open(_) => self.body(window, cx),
        };
        let main = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(body)
            .children(self.contents(window, cx));
        let whole = reader::whole("book-reader", self.title(cx), &self.focus, cx)
            .on_key_down(cx.listener(Self::key))
            .child(self.bar(window, cx))
            .child(main);
        reader::comes(whole)
    }
}
