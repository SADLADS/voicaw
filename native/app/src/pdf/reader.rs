//! The reader of a PDF, over all of the window under its title bar (`PdfReader.jsx`): fetching it, its password, its pages
//! with a bar over them, and where it was left.

use std::sync::Arc;
use std::time::Duration;

use futures::channel::mpsc::UnboundedReceiver;
use gpui::{
    Animation, AnimationExt, App, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, KeyDownEvent, Render, Role, SharedString, Task, Window, div, prelude::*,
    px, size,
};
use tokio::sync::watch;
use voicaw_client::attachment::{Address, Failed as NotHere, Store, Stored};
use voicaw_client::editor::Field;
use voicaw_client::problem::{Problem, Sort};
use voicaw_client::reading::{Mark, Reading, name_of};
use voicaw_client::theme::TEXT_LG;
use voicaw_pdf::Error;
use zeroize::Zeroizing;

use super::drawer::{Drawer, Told};
use super::{PdfPages, Zoom};
use crate::button::{Button, Kind};
use crate::failed::Failed;
use crate::form::{field, framed};
use crate::frame::{Over, keep_inside, open_over};
use crate::home::Home;
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::ui::{colour, ease_out, text, trouble};

const COMES: Duration = Duration::from_millis(120);
/// Where it is, is kept once nothing's moved for this long.
const KEEP_AFTER: Duration = Duration::from_millis(400);
/// So is what's typed looked for.
const FIND_AFTER: Duration = Duration::from_millis(250);

enum State {
    /// How much of it is here, from 0 to 1.
    Coming(f32),
    Opening,
    Locked {
        password: Entity<MessageBox>,
        /// The one before didn't open it.
        is_wrong: bool,
    },
    Failed(Entity<Failed>),
    Open(Entity<PdfPages>),
}

/// Looking for something.
pub(super) struct Find {
    pub field: Entity<MessageBox>,
    pub waiting: Option<Task<()>>,
}

pub struct Reader {
    pub(super) name: SharedString,
    pub(super) file: Option<Arc<Vec<u8>>>,
    state: State,
    /// Where it's kept how far somebody was, and as what. None: it isn't.
    reading: Option<(Arc<Reading>, String)>,
    /// The number of the page.
    pub(super) number: Entity<MessageBox>,
    pub(super) find: Option<Find>,
    pub(super) shows_contents: bool,
    keeping: Option<Task<()>>,
    pub(super) focus: FocusHandle,
    pub(super) close: FocusHandle,
}

impl EventEmitter<DismissEvent> for Reader {}

impl Focusable for Reader {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.close.clone()
    }
}

impl Over for Reader {
    fn own_focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn is_page(&self) -> bool {
        true
    }
}

pub fn open(of: &Arc<Address>, name: SharedString, window: &mut Window, cx: &mut App) {
    let reader = cx.new(|cx| Reader::new(of, name, window, cx));
    open_over(reader, window, cx);
}

impl Reader {
    fn new(
        of: &Arc<Address>,
        name: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let home = Home::of(cx);
        let reading = home.and_then(|home| Some(home.read(cx).chats()?.reading.clone()));
        // One that isn't sent yet has no name there.
        let known = name_of(&of.url).filter(|_| of.here.is_none()).map(str::to_owned);
        let number = super::bars::number_field(window, cx);
        cx.subscribe_in(&number, window, Self::numbered).detach();
        cx.on_blur(&number.focus_handle(cx), window, |this, window, cx| {
            this.show_number(window, cx);
        })
        .detach();
        cx.on_release(|this, cx| this.keep(cx)).detach();
        Self::fetch(of.clone(), window, cx);
        Self {
            name,
            file: None,
            state: State::Coming(0.),
            reading: reading.zip(known),
            number,
            find: None,
            shows_contents: false,
            keeping: None,
            focus: cx.focus_handle(),
            close: cx.focus_handle(),
        }
    }

    pub(super) fn pages(&self) -> Option<&Entity<PdfPages>> {
        if let State::Open(pages) = &self.state { Some(pages) } else { None }
    }

    // ------------------------------------------------------------ opening it

    fn fetch(of: Arc<Address>, window: &Window, cx: &mut Context<Self>) {
        let (told, mut hears) = watch::channel(0.);
        let coming = cx.background_spawn(async move {
            let store = Store::get().ok_or(NotHere::Network)?;
            store.whole_told(Stored::File(of), told).await
        });
        cx.spawn_in(window, async move |this, cx| {
            while hears.changed().await.is_ok() {
                let now = *hears.borrow_and_update();
                let tell = |this: &mut Self, cx: &mut Context<Self>| {
                    this.state = State::Coming(now);
                    cx.notify();
                };
                // Closed: it isn't fetched any more.
                if this.update(cx, tell).is_err() {
                    return;
                }
            }
            let file = coming.await;
            let _ = this.update_in(cx, |this, window, cx| match file {
                Ok(file) => {
                    this.file = Some(Arc::new(file));
                    this.unlock(Zeroizing::default(), window, cx);
                }
                Err(failed) => {
                    let (sort, words) = match failed {
                        NotHere::Network => (Sort::Unreachable, "errors.text.offline"),
                        _ => (Sort::Broken, "errors.text.unknown"),
                    };
                    let problem = Problem { sort, ..Problem::new(cx.t(words)) };
                    this.fail("media.attachment.downloadFailed", problem, window, cx);
                }
            });
        })
        .detach();
    }

    fn fail(
        &mut self,
        title: &'static str,
        problem: Problem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = cx.t(title);
        self.state = State::Failed(cx.new(|cx| Failed::pane(problem, window, cx).title(title)));
        cx.notify();
    }

    fn unlock(&mut self, password: Zeroizing<String>, window: &Window, cx: &mut Context<Self>) {
        let Some(file) = self.file.clone() else { return };
        self.state = State::Opening;
        let is_tried = !password.is_empty();
        let opening = cx.background_spawn(async move { Drawer::open(file, password) });
        cx.spawn_in(window, async move |this, cx| {
            let opened = opening.await;
            let _ = this.update_in(cx, |this, window, cx| match opened {
                Ok((drawer, told)) => this.show(drawer, told, window, cx),
                Err(Error::Password) => this.ask(is_tried, window, cx),
                Err(_) => {
                    let problem = Problem::new(cx.t("media.pdf.cantOpen"));
                    this.fail("media.pdf.cantOpenTitle", problem, window, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn ask(&mut self, is_wrong: bool, window: &mut Window, cx: &mut Context<Self>) {
        let password = field(Field::Secret, "", None, window, cx);
        let label = cx.t("media.pdf.password");
        password.update(cx, |field, _| field.set_label(label));
        cx.subscribe_in(&password, window, |this, _, event: &BoxEvent, window, cx| match event {
            BoxEvent::Submitted => this.enter(window, cx),
            _ => cx.notify(),
        })
        .detach();
        password.focus_handle(cx).focus(window, cx);
        self.state = State::Locked { password, is_wrong };
        cx.notify();
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let State::Locked { password, .. } = &self.state else { return };
        let given = Zeroizing::new(password.read(cx).editor().text().to_owned());
        if !given.is_empty() {
            password.update(cx, MessageBox::clear);
            self.focus.focus(window, cx);
            self.unlock(given, window, cx);
        }
    }

    fn show(
        &mut self,
        drawer: Drawer,
        told: UnboundedReceiver<Told>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left = self.reading.as_ref().and_then(|(reading, name)| reading.find(name));
        let first = left.map_or((0, 0.), |Mark::Pdf { page, down }| (page, down));
        let zoom = cx.settings().pdf_zoom;
        let pages = cx.new(|cx| PdfPages::new(drawer, told, zoom, Some(first), cx));
        let mut page = None;
        cx.observe_in(&pages, window, move |this, pages, window, cx| {
            let now = Some(pages.read(cx).page());
            if std::mem::replace(&mut page, now) != now {
                this.show_number(window, cx);
            }
            this.keeping = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(KEEP_AFTER).await;
                let _ = this.update(cx, |this, cx| this.keep(cx));
            }));
            cx.notify();
        })
        .detach();
        self.state = State::Open(pages);
        self.show_number(window, cx);
        cx.notify();
    }

    /// Where it is, and how large.
    fn keep(&mut self, cx: &mut App) {
        let Some(pages) = self.pages() else { return };
        let (at, zoom) = (pages.read(cx).at(), pages.read(cx).zoom());
        let zoom = if let Zoom::Scale(scale) = zoom { Zoom::scale(scale) } else { zoom };
        if cx.settings().pdf_zoom != zoom {
            cx.change_settings(|it| it.pdf_zoom = zoom);
        }
        if let (Some((reading, name)), Some((page, down))) = (&self.reading, at) {
            reading.leave(name, Mark::Pdf { page, down });
            let reading = reading.clone();
            // Without room on the disk it opens at its start.
            cx.background_spawn(async move { drop(reading.keep()) }).detach();
        }
    }

    // ------------------------------------------------------------ what's done with it

    /// The page it's on, unless another one's being typed.
    fn show_number(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pages) = self.pages() else { return };
        let page = (pages.read(cx).page() + 1).to_string();
        self.number.update(cx, |field, cx| {
            if field.editor().text() != page {
                field.edit(window, cx, |editor| {
                    editor.select_all();
                    editor.type_text(&page);
                });
            }
        });
    }

    fn numbered(
        &mut self,
        field: &Entity<MessageBox>,
        event: &BoxEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = field.read(cx).editor().text().to_owned();
        match event {
            BoxEvent::Submitted => {
                // Nothing typed is the first one, as in today's app; too many digits, the last.
                let page = if typed.is_empty() { 1 } else { typed.parse().unwrap_or(usize::MAX) };
                self.go_to(page.saturating_sub(1), cx);
                self.show_number(window, cx);
            }
            BoxEvent::Changed { edited: true } => {
                let digits: String = typed.chars().filter(char::is_ascii_digit).collect();
                if digits != typed {
                    field.update(cx, |field, cx| {
                        field.edit(window, cx, |editor| {
                            editor.select_all();
                            editor.type_text(&digits);
                        });
                    });
                }
                super::bars::centre(field, window, cx);
            }
            _ => {}
        }
    }

    pub(super) fn go_to(&mut self, page: usize, cx: &mut Context<Self>) {
        if let Some(pages) = self.pages() {
            pages.update(cx, |pages, cx| {
                pages.go_to(page.min(pages.count() - 1), cx);
            });
        }
    }

    pub(super) fn set_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        if let Some(pages) = self.pages() {
            pages.update(cx, |pages, cx| pages.set_zoom(zoom, cx));
        }
    }

    pub(super) fn step_zoom(&mut self, by: f32, cx: &mut Context<Self>) {
        if let Some(pages) = self.pages() {
            let zoom = Zoom::scale(pages.read(cx).scale() * by);
            self.set_zoom(zoom, cx);
        }
    }

    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shows_contents = false;
        if self.find.is_none() {
            let field = field(Field::Line, cx.t("media.pdf.findPlaceholder"), None, window, cx);
            let label = cx.t("media.pdf.find");
            field.update(cx, |field, _| {
                field.set_label(label);
                field.set_padding(size(px(12.), px(6.)));
            });
            cx.subscribe_in(&field, window, |this, _, event: &BoxEvent, _, cx| match event {
                BoxEvent::Submitted => this.find_next(false, cx),
                BoxEvent::Changed { edited: true } => this.look(cx),
                _ => {}
            })
            .detach();
            self.find = Some(Find { field, waiting: None });
        }
        if let Some(find) = &self.find {
            find.field.focus_handle(cx).focus(window, cx);
            find.field.update(cx, |field, cx| field.edit(window, cx, |editor| editor.select_all()));
        }
        cx.notify();
    }

    /// Once they've stopped typing for a moment.
    fn look(&mut self, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else { return };
        find.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FIND_AFTER).await;
            let _ = this.update(cx, |this, cx| {
                let Some(find) = &mut this.find else { return };
                find.waiting = None;
                let words = find.field.read(cx).editor().text().to_owned();
                if let Some(pages) = this.pages() {
                    pages.update(cx, |pages, cx| pages.find(&words, cx));
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn find_next(&mut self, is_back: bool, cx: &mut Context<Self>) {
        if let Some(pages) = self.pages() {
            pages.update(cx, |pages, cx| pages.find_next(is_back, cx));
        }
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        if let Some(pages) = self.pages() {
            pages.update(cx, |pages, cx| pages.find("", cx));
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Escape: whatever was opened last.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.is_some() {
            self.close_find(window, cx);
        } else if self.shows_contents {
            self.shows_contents = false;
            cx.notify();
        } else {
            cx.emit(DismissEvent);
        }
    }

    /// Before the fields hear of it.
    fn key_first(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let is_finding = self.find.as_ref().is_some_and(|find| {
            find.field.read(cx).editor().composing().is_none() && key.key == "enter"
        });
        if is_finding && key.modifiers.shift && !key.modifiers.control {
            self.find_next(true, cx);
            cx.stop_propagation();
        }
    }

    /// Those fields keep their keys.
    fn is_typing(&self, window: &Window, cx: &App) -> bool {
        let find = self.find.as_ref().map(|find| &find.field);
        let mut fields = find.into_iter().chain([&self.number]);
        fields.any(|field| field.focus_handle(cx).is_focused(window))
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (key, held) = (&event.keystroke, event.keystroke.modifiers);
        match key.key.as_str() {
            "escape" => self.back(window, cx),
            "tab" if !held.control && !held.alt => {
                keep_inside(&self.focus, held.shift, window, cx);
            }
            _ => {
                let Some(pages) = self.pages().cloned() else { return };
                let typed = key.key_char.as_deref().unwrap_or(&key.key);
                if held.secondary(cx) && !held.alt {
                    match typed {
                        "f" | "F" => self.open_find(window, cx),
                        "+" | "=" => self.step_zoom(1.2, cx),
                        "-" => self.step_zoom(1. / 1.2, cx),
                        "0" => self.set_zoom(Zoom::Auto, cx),
                        "c" => {
                            if !pages.update(cx, |pages, cx| pages.copy(cx)) {
                                return;
                            }
                        }
                        "a" => pages.update(cx, PdfPages::select_all),
                        _ => return,
                    }
                } else if self.is_typing(window, cx)
                    || !pages.update(cx, |pages, cx| pages.key(event, cx))
                {
                    return;
                }
            }
        }
        cx.stop_propagation();
    }

    // ------------------------------------------------------------ drawing it

    fn status(&self, words: SharedString, cx: &App) -> Div {
        let words = div()
            .id("pdf-status")
            .role(Role::Status)
            .aria_label(words.clone())
            .p(px(24.))
            .text_color(colour(cx.colours().fg_muted))
            .child(text(words));
        div().size_full().flex().items_center().justify_center().child(words)
    }

    fn password(
        &self,
        password: &Entity<MessageBox>,
        is_wrong: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let colours = cx.colours();
        let is_empty = password.read(cx).editor().text().is_empty();
        let muted = colour(colours.fg_muted);
        let wrong = is_wrong.then(|| {
            trouble(cx.t("media.pdf.passwordWrong"), cx)
                .mt_0()
                .text_color(colour(colours.danger_text))
        });
        let cancel = Button::new("cancel", cx.t("media.pdf.cancel"))
            .kind(Kind::Secondary)
            .called("cancel")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        let unlock = Button::new("unlock", cx.t("media.pdf.unlock"))
            .called("unlock")
            .disabled(is_empty)
            .on_press(cx.listener(|this, _, window, cx| this.enter(window, cx)));
        let title = div().text_size(px(TEXT_LG)).line_height(px(TEXT_LG * 1.2));
        let within = div()
            .w(px(380.))
            .max_w_full()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .rounded(px(voicaw_client::theme::RADIUS_LG))
            .bg(colour(colours.popup))
            .child(
                title
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(cx.t("media.pdf.passwordTitle"))),
            )
            .child(div().text_color(muted).child(text(cx.t("media.pdf.passwordHint"))))
            .child(framed(password, window, cx).named("pdf-password"))
            .children(wrong)
            .child(div().flex().justify_end().gap(px(8.)).child(cancel).child(unlock));
        div().size_full().px(px(16.)).flex().items_center().justify_center().child(within)
    }
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let body = match &self.state {
            State::Coming(at) if *at > 0. && *at < 1. => {
                let percent = (at * 100.).floor();
                let words = cx.t_with("media.attachment.downloading", &[("percent", &percent)]);
                self.status(words, cx).into_any_element()
            }
            State::Coming(_) | State::Opening => {
                self.status(cx.t("media.pdf.opening"), cx).into_any_element()
            }
            State::Locked { password, is_wrong } => {
                self.password(&password.clone(), *is_wrong, window, cx).into_any_element()
            }
            State::Failed(failed) => failed.clone().into_any_element(),
            State::Open(pages) => pages.clone().into_any_element(),
        };
        let main = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(colour(colours.bg_subtle))
            .child(body)
            .children(self.contents(window, cx));
        div()
            .id("pdf-reader")
            .named("pdf-reader")
            .role(Role::Dialog)
            .aria_label(self.name.clone())
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key_first))
            .on_key_down(cx.listener(Self::key))
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .bg(colour(colours.bg_base))
            .text_color(colour(colours.fg))
            .child(self.bar(window, cx))
            .children(self.find_bar(window, cx))
            .child(main)
            .with_animation(
                "pdf-reader-comes",
                Animation::new(COMES).with_easing(ease_out),
                |it, done| it.opacity(done),
            )
    }
}
