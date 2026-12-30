//! A file that a bot sent with a message (`MessageFiles.jsx`): a picture, a video, a sound, or a box to save it by.

use gpui::{
    App, ClickEvent, Context, Div, Entity, EventEmitter, Render, Role, SharedString, Window, div,
    prelude::*, px,
};
use voicaw_client::attachment::{Shown, Stored, shown_here};
use voicaw_client::chat::File;

use super::Pressed;
use super::attached::{read_button, saving};
use super::words::Target;
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clip::{Clip, Of};
use crate::downloads::{self, Downloads, Status};
use crate::look::Looks;
use crate::named::Named;
use crate::pictures::{Chosen, Picture, PictureView, Shape, Shot, Source};
use crate::ui::{colour, icon, text, under_pointer};
use crate::voice::Voice;

pub(super) struct Enclosed {
    of: File,
    name: SharedString,
    is: Is,
    /// What's told of saving it.
    status: Option<Status>,
}

enum Is {
    Picture(Entity<PictureView>),
    Video(Entity<Clip>),
    Sound(Entity<Voice>),
    Book,
    Pdf,
    Other,
}

impl EventEmitter<Pressed> for Enclosed {}

/// Always with a digit after the point (`fileSize`).
fn in_words(bytes: u64, cx: &App) -> SharedString {
    const KILO: f64 = 1024.;
    let (key, size) = match bytes as f64 {
        few if few < KILO => ("media.size.bytes", bytes.to_string()),
        some if some < KILO * KILO => ("media.size.kilobytes", format!("{:.1}", some / KILO)),
        many => ("media.size.megabytes", format!("{:.1}", many / KILO / KILO)),
    };
    cx.t_with(key, &[("size", &size)])
}

impl Enclosed {
    /// `message`: the one it's in.
    pub fn new(of: File, message: Of, cx: &mut Context<Self>) -> Self {
        let (address, name) = (of.address.clone(), SharedString::from(of.name.clone()));
        let is = match shown_here((*address).clone(), &name) {
            Shown::Picture(_) => {
                let picture = Picture {
                    source: Source::Stored(Stored::File(address.clone())),
                    size: address.shape,
                    name: of.description.clone().map_or_else(|| name.clone(), Into::into),
                    is_spoiler: false,
                };
                let view = cx.new(|cx| PictureView::new(picture, Shape::Sent, cx));
                cx.observe(&view, |_, _, cx| cx.notify()).detach();
                cx.subscribe(&view, |_, view, chosen: &Chosen, cx| {
                    cx.emit(Pressed(Target::of(chosen, &view, cx)));
                })
                .detach();
                Is::Picture(view)
            }
            Shown::Video(it) => Is::Video(cx.new(|cx| Clip::stored(it, name.clone(), message, cx))),
            Shown::Book(_) => Is::Book,
            Shown::Pdf(_) => Is::Pdf,
            _ if address.kind.starts_with("audio/") => {
                Is::Sound(cx.new(|_| Voice::new(address.clone(), name.clone())))
            }
            _ => Is::Other,
        };
        cx.observe_global::<Downloads>(|this, cx| {
            let now = downloads::status(&this.of.address, cx);
            if this.status != now {
                this.status = now;
                cx.notify();
            }
        })
        .detach();
        Self { status: downloads::status(&address, cx), of, name, is }
    }

    /// To be looked at by itself, if it's shown.
    pub fn shot(&self, cx: &App) -> Option<Shot> {
        let Is::Picture(view) = &self.is else { return None };
        let picture = view.read(cx);
        picture.is_open(cx).then(|| picture.shot())
    }

    pub fn video(&self) -> Option<&Entity<Clip>> {
        if let Is::Video(clip) = &self.is { Some(clip) } else { None }
    }

    pub fn is_of(&self, file: &File) -> bool {
        self.of == *file
    }

    fn framed(cx: &Context<Self>) -> Div {
        let colours = cx.colours();
        div()
            .max_w(px(420.))
            .px(px(12.))
            .py(px(10.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(6.))
            .bg(colour(colours.bg_elevated))
    }

    fn called(&self, cx: &Context<Self>) -> Div {
        let shade = colour(cx.colours().accent_text);
        div().min_w_0().text_color(shade).child(text(self.name.clone()))
    }

    /// All of it saves the file.
    fn saves(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (of, name) = (self.of.address.clone(), self.name.clone());
        let focus = own_focus("save".into(), window, cx).tab_stop(true);
        let shade = colour(cx.colours().fg_muted);
        let mark = icon(icon::FILE).size(px(22.)).text_color(shade);
        let mark = div().flex_none().w(px(27.5)).flex().justify_center().child(mark);
        let size = of.size.map(|size| in_words(size, cx)).unwrap_or_default();
        let says = saving(self.status, cx).unwrap_or(size);
        let says = div()
            .text_size(px(13.))
            .line_height(px(20.8))
            .my(px(4.))
            .text_color(shade)
            .child(text(says));
        Self::framed(cx)
            .id("save")
            .named("bot-file")
            .role(Role::Link)
            .aria_label(cx.t_with("media.attachment.download", &[("name", &self.name)]))
            .track_focus(&focus)
            .relative()
            .cursor_pointer()
            .on_click(move |_: &ClickEvent, _, cx| downloads::save(&of, &name, cx))
            .child(under_pointer())
            .child(mark)
            .child(self.called(cx))
            .child(says)
            .children(ring(&focus, 6., 0., window, cx))
    }
}

impl Render for Enclosed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = div().w_full().flex();
        match &self.is {
            // No wider than it is.
            Is::Picture(view) if !view.read(cx).has_failed() => div().w_full().child(view.clone()),
            Is::Video(view) => div().w_full().child(view.clone()),
            Is::Sound(voice) => {
                row.child(Self::framed(cx).child(self.called(cx)).child(voice.clone()))
            }
            Is::Book | Is::Pdf => {
                let is_pdf = matches!(self.is, Is::Pdf);
                let read = read_button(&self.of.address, &self.name, is_pdf, window, cx);
                let saves = self.saves(window, cx);
                row.flex_wrap().items_center().gap(px(8.)).child(saves).child(read)
            }
            Is::Picture(_) | Is::Other => row.child(self.saves(window, cx)),
        }
    }
}
