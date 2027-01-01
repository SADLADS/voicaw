//! A file in a message (`Attachment.jsx`): a picture, or a box with what it's called and how to get it.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, EventEmitter, Render, Role, SharedString,
    Stateful, Window, div, prelude::*, px,
};
use voicaw_client::attachment::{Address, Shown, Stored, shown, shown_here};
use voicaw_client::chat;

use super::words::Target;
use super::{MessageText, Pressed};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clip::{Clip, Of};
use crate::downloads::{self, Downloads, Status};
use crate::look::Looks;
use crate::named::Named;
use crate::pictures::{Chosen, Picture, PictureView, Shape, Shot, Source};
use crate::sound_player::SoundPlayer;
use crate::ui::{TEXT, colour, icon, text, tip, under_pointer};
use crate::voice::Voice;

/// Between a row's middle and its baseline: half of how high small letters are.
pub(super) const MIDDLE: f32 = 3.75;

/// How it sits in the text it's in.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Sits {
    /// In a line, as it isn't known yet what it is.
    InLine,
    /// By itself on its row, however little it takes of it (`rehypeOwnLines.js`).
    Alone,
    /// Likewise, and what it's called is copied with the text.
    AloneNamed,
}

pub(super) struct Attached {
    name: SharedString,
    shown: Shown,
    /// It, or the smaller one of what it is.
    picture: Option<Entity<PictureView>>,
    voice: Option<Entity<Voice>>,
    sound: Option<Entity<SoundPlayer>>,
    video: Option<Entity<Clip>>,
    /// What's told of saving it.
    status: Option<Status>,
}

impl EventEmitter<Pressed> for Attached {}

impl Attached {
    /// `store`: where the server's files are. `here`: it, if it isn't sent yet. `message`: the one it's in.
    pub fn new(
        address: &str,
        name: &str,
        store: Option<&str>,
        here: Option<&chat::Attached>,
        message: Of,
        cx: &mut Context<Self>,
    ) -> Self {
        let shown = match here {
            Some(here) => shown_here(here.address(), name),
            None => shown(address, name, store),
        };
        if let Some(here) = here.filter(|here| here.known().is_none()).cloned() {
            let (address, name, message) = (address.to_owned(), name.to_owned(), message.clone());
            cx.spawn(async move |this, cx| {
                here.look().await;
                // Fails when it's gone.
                let _ = this.update(cx, |this, cx| {
                    *this = Self::new(&address, &name, None, Some(&here), message, cx);
                    cx.notify();
                });
            })
            .detach();
        }
        let name: SharedString = if name.is_empty() {
            cx.t("media.attachment.defaultName")
        } else {
            name.to_owned().into()
        };
        let of = |source, size, shape| {
            Some((Picture { source, size, name: name.clone(), is_spoiler: false }, shape))
        };
        let picture = match &shown {
            Shown::Picture(it) => {
                let whole = Stored::File(it.clone());
                let small = it.poster.as_ref().map(|_| Stored::Small(it.clone()));
                of(Source::Stored(small.unwrap_or(whole)), it.shape, Shape::Alone)
            }
            Shown::Book(it) | Shown::Pdf(it) if it.poster.is_some() => {
                of(Source::Stored(Stored::Small(it.clone())), it.shape, Shape::Book)
            }
            Shown::Gif(it) => {
                of(Source::Gif(it.url.clone()), it.width.zip(it.height), Shape::Alone)
            }
            Shown::Old(it) => of(Source::Stored(Stored::Plain(it.url.clone())), None, Shape::Alone),
            Shown::Site(it) => of(Source::Site(it.url.clone()), None, Shape::Alone),
            _ => None,
        };
        let picture = picture.map(|(mut picture, shape)| {
            picture.is_spoiler = sealed(&shown).is_some_and(|it| it.is_spoiler);
            let view = cx.new(|cx| PictureView::new(picture, shape, cx));
            cx.observe(&view, |_, _, cx| cx.notify()).detach();
            cx.subscribe(&view, |_, view, chosen: &Chosen, cx| {
                cx.emit(Pressed(Target::of(chosen, &view, cx)));
            })
            .detach();
            view
        });
        let status = sealed(&shown).and_then(|it| downloads::status(it, cx));
        if sealed(&shown).is_some() {
            cx.observe_global::<Downloads>(|this, cx| {
                let now = sealed(&this.shown).and_then(|it| downloads::status(it, cx));
                if this.status != now {
                    this.status = now;
                    cx.notify();
                }
            })
            .detach();
        }
        let voice = match &shown {
            Shown::Voice(it) => Some(cx.new(|cx| Voice::new(it.clone(), name.clone(), cx))),
            _ => None,
        };
        let sound = match &shown {
            Shown::Sound(it) => Some(SoundPlayer::made(it.clone(), name.clone(), cx)),
            _ => None,
        };
        let video = match &shown {
            Shown::Video(it) => {
                Some(cx.new(|cx| Clip::stored(it.clone(), name.clone(), message, cx)))
            }
            _ => None,
        };
        Self { name, shown, picture, voice, sound, video, status }
    }

    pub fn sits(&self) -> Sits {
        match self.shown {
            Shown::Waiting | Shown::Draft => Sits::InLine,
            Shown::Picture(_)
            | Shown::Video(_)
            | Shown::Gif(_)
            | Shown::Old(_)
            | Shown::Site(_) => Sits::Alone,
            Shown::Voice(_) | Shown::Sound(_) | Shown::Book(_) | Shown::Pdf(_) | Shown::File(_) => {
                Sits::AloneNamed
            }
        }
    }

    /// To be looked at by itself, if it's shown.
    pub fn shot(&self, cx: &App) -> Option<Shot> {
        let is_document = matches!(self.shown, Shown::Book(_) | Shown::Pdf(_));
        let picture = self.picture.as_ref().filter(|_| !is_document)?.read(cx);
        picture.is_open(cx).then(|| picture.shot())
    }

    pub fn video(&self) -> Option<&Entity<Clip>> {
        self.video.as_ref()
    }

    pub fn is_waiting(&self) -> bool {
        self.shown == Shown::Waiting
    }

    /// The second line of its box. `has_failed`: it couldn't be shown.
    fn detail(&self, it: &Address, has_failed: bool, cx: &Context<Self>) -> SharedString {
        match self.status {
            Some(Status::Coming(1.)) => cx.t("media.attachment.decrypting"),
            status if let Some(says) = saving(status, cx) => says,
            _ if has_failed => cx.t("media.attachment.downloadFailed"),
            _ => {
                let size = it.size.map(|size| downloads::in_words(size, cx)).unwrap_or_default();
                match it.pages.filter(|_| matches!(self.shown, Shown::Pdf(_))) {
                    Some(pages) => {
                        cx.t_count("media.pdf.pagesAndSize", pages.into(), &[("size", &size)])
                    }
                    None => size,
                }
            }
        }
    }

    fn saves(&self, it: &Arc<Address>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let says = cx.t_with("media.attachment.download", &[("name", &self.name)]);
        let focus = own_focus("save".into(), window, cx).tab_stop(true);
        let is_busy = matches!(self.status, Some(Status::Coming(_)));
        let (of, name) = (it.clone(), self.name.clone());
        div()
            .id("save")
            .named_as(|| format!("save {}", self.name))
            .role(Role::Button)
            .aria_label(says.clone())
            .track_focus(&focus)
            .relative()
            .flex_none()
            .w(px(36.75))
            .h(px(36.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .bg(colour(colours.accent))
            .tooltip(tip(says))
            .child(under_pointer())
            .map(|it| match is_busy {
                true => it.opacity(0.6),
                false => it
                    .cursor_pointer()
                    .hover(|it| it.bg(colour(colours.accent_hover)))
                    .on_click(move |_: &ClickEvent, _, cx| downloads::save(&of, &name, cx)),
            })
            .child(icon(icon::DOWNLOAD).size(px(TEXT)).text_color(colour(colours.on_accent)))
            .children(ring(&focus, 6., 0., window, cx))
            .into_any_element()
    }

    fn file(
        &self,
        it: &Arc<Address>,
        has_failed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colours = cx.colours();
        let is_pdf = matches!(self.shown, Shown::Pdf(_));
        let is_document = is_pdf || matches!(self.shown, Shown::Book(_));
        let mark = match &self.shown {
            Shown::Pdf(_) => icon::FILE_PDF,
            Shown::Book(_) => icon::BOOK,
            _ => icon::FILE,
        };
        let mark = icon(mark).size(px(24.)).flex_none().text_color(colour(colours.fg_muted));
        let mark = div().flex_none().self_center().w(px(30.)).flex().justify_center().child(mark);
        let mark = mark.into_any_element();
        let cover = self.picture.as_ref().filter(|it| is_document && !it.read(cx).has_failed());
        let front = cover.map_or(mark, |it| it.clone().into_any_element());
        let words = div()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("name")
                    .truncate()
                    .tooltip(tip(self.name.clone()))
                    .child(text(self.name.clone())),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(19.2))
                    .text_color(colour(colours.fg_muted))
                    .child(text(self.detail(it, has_failed, cx))),
            )
            .when(is_document, |words| {
                let read = read_button(it, &self.name, is_pdf, window, cx);
                words.child(read.self_start().mt(px(8.)))
            });
        let saves = div().flex_none().self_center().child(self.saves(it, window, cx));
        let file = div()
            .max_w(px(360.))
            .px(px(10.))
            .py(px(8.))
            .flex()
            .items_center()
            .when(is_document, |it| it.items_start())
            .gap(px(10.))
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(8.))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg))
            .child(front)
            .child(words)
            .child(saves);
        // No wider than it is.
        div().my(px(4.)).flex().child(file).into_any_element()
    }

    /// Only what it's called.
    fn missing(&self, cx: &Context<Self>) -> AnyElement {
        div()
            .italic()
            .text_color(colour(cx.colours().fg_muted))
            .child(text(format!("📎 {}", self.name)))
            .into_any_element()
    }
}

/// How saving a file is going, if it is.
pub(super) fn saving(status: Option<Status>, cx: &App) -> Option<SharedString> {
    match status? {
        Status::Coming(at) => {
            let percent = (at * 100.).floor().to_string();
            Some(cx.t_with("media.attachment.downloading", &[("percent", &percent)]))
        }
        Status::Failed => Some(cx.t("media.attachment.downloadFailed")),
        Status::Asking => None,
    }
}

/// Opens it in its reader.
pub(super) fn read_button<V: EventEmitter<Pressed>>(
    it: &Arc<Address>,
    name: &SharedString,
    is_pdf: bool,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let colours = cx.colours();
    let (says, called) = match is_pdf {
        true => ("media.pdf.open", "media.pdf.openName"),
        false => ("media.epub.read", "media.epub.readName"),
    };
    let focus = own_focus("read".into(), window, cx).tab_stop(true);
    let target = Target::Document(it.clone(), name.clone());
    div()
        .id("read")
        .named_as(|| format!("read {name}"))
        .role(Role::Button)
        .aria_label(cx.t_with(called, &[("name", name)]))
        .track_focus(&focus)
        .relative()
        .px(px(12.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(9.5))
        .rounded(px(6.))
        .bg(colour(colours.bg_hover))
        .text_size(px(14.))
        .line_height(px(21.))
        .cursor_pointer()
        .hover(|it| it.bg(colour(colours.bg_elevated_hover)))
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(Pressed(target.clone()))))
        .child(under_pointer())
        .child(
            div()
                .w(px(17.5))
                .flex()
                .justify_center()
                .child(icon(icon::BOOK_OPEN).size(px(14.)).text_color(colour(colours.fg))),
        )
        .child(text(cx.t(says)))
        .children(ring(&focus, 6., 0., window, cx))
}

/// What of the server's files it is.
fn sealed(shown: &Shown) -> Option<&Arc<Address>> {
    match shown {
        Shown::Picture(it)
        | Shown::Video(it)
        | Shown::Voice(it)
        | Shown::Sound(it)
        | Shown::Book(it)
        | Shown::Pdf(it)
        | Shown::File(it) => Some(it),
        Shown::Gif(_) | Shown::Old(_) | Shown::Site(_) | Shown::Waiting | Shown::Draft => None,
    }
}

impl Render for Attached {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(voice) = &self.voice {
            return voice.clone().into_any_element();
        }
        if let Some(sound) = self.sound.as_ref().filter(|it| !it.read(cx).cant_play(cx)) {
            return sound.clone().into_any_element();
        }
        if let Some(video) = &self.video {
            return video.clone().into_any_element();
        }
        let has_failed = self.picture.as_ref().is_some_and(|it| it.read(cx).has_failed());
        match (&self.shown, &self.picture) {
            (Shown::Picture(it), _) if has_failed => self.file(&it.clone(), true, window, cx),
            (Shown::Gif(_) | Shown::Old(_) | Shown::Site(_), _) if has_failed => self.missing(cx),
            (Shown::Picture(_) | Shown::Gif(_) | Shown::Old(_) | Shown::Site(_), Some(picture)) => {
                picture.clone().into_any_element()
            }
            (shown, _) => match sealed(shown).cloned() {
                Some(it) => self.file(&it, false, window, cx),
                None => self.missing(cx),
            },
        }
    }
}

impl MessageText {
    /// One that has its row by itself. `hidden`: by this spoiler of the text around it.
    pub(super) fn alone(
        &self,
        view: &Entity<Attached>,
        hidden: Option<u16>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = div().w_full();
        let Some(spoiler) = hidden else {
            return row.child(view.clone()).into_any_element();
        };
        let target = Target::Spoiler(spoiler);
        let shade = colour(cx.colours().spoiler);
        let behind = div().relative().child(div().invisible().child(view.clone()));
        let over = div()
            .id("hidden")
            .role(Role::Button)
            .aria_label(cx.t("chat.message.spoiler"))
            .absolute()
            .inset_0()
            .rounded(px(3.))
            .bg(shade)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.press(target.clone(), false, cx)));
        row.flex().child(behind.child(over)).into_any_element()
    }

    /// Makes those of `files`, by their addresses and names, that aren't there yet.
    pub(super) fn attach(&mut self, files: Vec<(String, String)>, cx: &mut Context<Self>) {
        let store = self.texts.known.store();
        for (address, name) in files {
            if self.texts.attached.contains_key(&address) {
                continue;
            }
            let number = address.strip_prefix("attachment:").and_then(|it| it.parse().ok());
            let here = self.texts.here.iter().find(|file| Some(file.number) == number).cloned();
            let of = self.of();
            let view = cx
                .new(|cx| Attached::new(&address, &name, store.as_deref(), here.as_ref(), of, cx));
            cx.subscribe(&view, |this, _, Pressed(target), cx| {
                this.press(target.clone(), false, cx);
            })
            .detach();
            let sits = view.read(cx).sits();
            self.texts.attached.insert(address, (view, sits));
        }
    }
}
