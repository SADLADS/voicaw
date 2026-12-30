//! What's attached to a message that's being written, over it (`AttachmentTray.jsx`): each with a button that takes it out
//! again, and pictures and videos with one that makes them a spoiler.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, Entity, EventEmitter, FontWeight, Render,
    Role, ScrollHandle, SharedString, Stateful, Task, Toggled, Window, div, prelude::*, px,
};
use voicaw_client::attachment::{Shown, Stored, shown_here};
use voicaw_client::chat::Attached;

use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::downloads;
use crate::look::Looks;
use crate::named::Named;
use crate::pictures::{Gallery, Picture, PictureView, Shape, Shot, Source, TILE};
use crate::scroll::sideways;
use crate::spaced::spaced;
use crate::ui::{colour, icon, text, tip, under_pointer};
use crate::viewer;

/// What's to be done with one, by its number.
pub enum Asked {
    Remove(u64),
    Spoiler(u64),
}

#[derive(Default)]
pub struct Tray {
    files: Vec<Attached>,
    pictures: HashMap<u64, Entity<PictureView>>,
    /// Those that nobody has looked at yet.
    looking: HashMap<u64, Task<()>>,
    scroll: ScrollHandle,
}

impl EventEmitter<Asked> for Tray {}

impl Tray {
    pub fn set(&mut self, files: Vec<Attached>, cx: &mut Context<Self>) {
        if self.files == files {
            return;
        }
        self.files = files;
        let is_here = |number: &u64| self.files.iter().any(|file| file.number == *number);
        self.pictures.retain(|number, _| is_here(number));
        self.looking.retain(|number, _| is_here(number));
        for file in self.files.clone() {
            self.show(&file, cx);
            if file.known().is_none() && !self.looking.contains_key(&file.number) {
                let (number, of) = (file.number, file);
                let look = cx.spawn(async move |this, cx| {
                    of.look().await;
                    // Fails when the chat's been left.
                    let _ = this.update(cx, |this: &mut Self, cx| {
                        let now = this.files.iter().find(|file| file.number == number).cloned();
                        if let Some(now) = now {
                            this.show(&now, cx);
                        }
                    });
                });
                self.looking.insert(number, look);
            }
        }
        cx.notify();
    }

    /// Its picture, if it has one by now.
    fn show(&mut self, file: &Attached, cx: &mut Context<Self>) {
        let source = match shown_here(file.address(), &file.name) {
            // As soon as it's there, however large it is.
            Shown::Picture(of) => Stored::File(of),
            Shown::Video(of) | Shown::Book(of) | Shown::Pdf(of) if of.poster.is_some() => {
                Stored::Small(of)
            }
            _ => return,
        };
        let shape = if file.is_spoiler { Shape::Veiled } else { Shape::Tile };
        let of = |source| Picture {
            source: Source::Stored(source),
            size: None,
            name: SharedString::new(file.name.clone()),
            is_spoiler: false,
        };
        // What's found out about a picture later doesn't change it here.
        let is_same =
            |view: &Entity<PictureView>| view.read(cx).is_like(&of(source.clone()), shape);
        if self.pictures.get(&file.number).is_some_and(is_same) {
            return;
        }
        let view = cx.new(|cx| PictureView::new(of(source), shape, cx));
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        self.pictures.insert(file.number, view);
        cx.notify();
    }

    /// One that's looked at by itself, among the others there.
    fn opens(
        &self,
        file: &Attached,
        picture: &Entity<PictureView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let number = file.number;
        let focus = own_focus(("look", number).into(), window, cx).tab_stop(true);
        let open = cx.listener(move |this, _: &ClickEvent, window, cx| {
            let pictures: Vec<_> =
                this.files.iter().filter(|it| it.kind.starts_with("image/")).collect();
            let at = pictures.iter().position(|it| it.number == number).unwrap_or(0);
            let shot = |file: &Attached| Shot {
                source: Source::Stored(Stored::File(file.address().into())),
                small: None,
                name: SharedString::new(file.name.clone()),
                size: Some(file.source.size()),
                extent: None,
            };
            let shots = pictures.into_iter().map(|it| Arc::new(shot(it))).collect();
            viewer::open(Arc::new(Gallery { shots, at }), None, window, cx);
        });
        div()
            .id(("look", number))
            .named("look")
            .role(Role::Button)
            .aria_label(cx.t_with("media.tray.view", &[("name", &file.name)]))
            .track_focus(&focus)
            .size_full()
            .cursor_pointer()
            .on_click(open)
            .child(picture.clone())
            // Inside, as what's outside isn't seen.
            .children(ring(&focus, 1., -6., window, cx))
            .into_any_element()
    }

    fn one(&self, file: &Attached, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let (number, name) = (file.number, SharedString::new(file.name.clone()));
        let picture = self.pictures.get(&number).filter(|it| !it.read(cx).has_failed());
        let is_video = file.kind.starts_with("video/");
        let is_seen = is_video || file.kind.starts_with("image/");
        let inside = match picture {
            Some(picture) if file.kind.starts_with("image/") => {
                self.opens(file, picture, window, cx)
            }
            Some(picture) => picture.clone().into_any_element(),
            None if is_video => div().into_any_element(),
            None => div()
                .size_full()
                .p(px(6.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .text_size(px(11.))
                .line_height(px(16.5))
                .text_color(colour(colours.fg_muted))
                .child(icon(icon::FILE).size(px(22.)).text_color(colour(colours.fg_muted)))
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_color(colour(colours.fg))
                        .child(text(name.clone())),
                )
                .child(text(downloads::in_words(file.source.size(), cx)))
                .into_any_element(),
        };
        let label = file.is_spoiler.then(|| {
            let words = cx.t("media.tray.spoiler").to_uppercase();
            let words = div()
                .px(px(6.))
                .py(px(2.))
                .rounded(px(10.))
                .bg(gpui::black().opacity(0.7))
                .text_size(px(10.))
                .line_height(px(15.))
                .font_weight(FontWeight::BOLD)
                .text_color(gpui::white())
                .child(spaced(words, px(0.4)));
            // Its middle's a little under the picture's.
            let place = div().absolute().left_0().w_full().top(px(TILE * 0.6 - 9.5));
            place.flex().justify_center().child(words)
        });
        let hides = is_seen.then(|| {
            let (says, called, sign) = match file.is_spoiler {
                true => {
                    ("media.tray.removeSpoiler", "media.tray.removeSpoilerFrom", icon::EYE_SLASH)
                }
                false => ("media.tray.markSpoiler", "media.tray.markNameSpoiler", icon::EYE),
            };
            let called = cx.t_with(called, &[("name", &name)]);
            let look = Round { sign, size: 11., is_on: file.is_spoiler, is_danger: false };
            let button = round(("spoiler", number).into(), called, look, window, cx)
                .aria_toggled(if file.is_spoiler { Toggled::True } else { Toggled::False })
                .tooltip(tip(cx.t(says)))
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(Asked::Spoiler(number));
                }));
            div().absolute().top(px(3.)).right(px(29.)).child(button.named("spoiler"))
        });
        let says = cx.t_with("media.tray.remove", &[("name", &name)]);
        let look = Round { sign: icon::XMARK, size: 12., is_on: false, is_danger: true };
        let removes = round(("remove", number).into(), says.clone(), look, window, cx)
            .tooltip(tip(says))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(Asked::Remove(number))));
        let removes = div().absolute().top(px(3.)).right(px(3.)).child(removes.named("remove"));
        div()
            .id(("file", number))
            .relative()
            .flex_none()
            .size(px(TILE + 2.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(6.))
            .bg(colour(colours.bg_subtle))
            .overflow_hidden()
            .tooltip(tip(name))
            .child(inside)
            .children(label)
            .children(hides)
            .child(removes)
            .into_any_element()
    }
}

struct Round {
    sign: &'static str,
    size: f32,
    is_on: bool,
    is_danger: bool,
}

/// A button on one, at its top.
fn round(
    id: ElementId,
    label: SharedString,
    look: Round,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let focus = own_focus(id.clone(), window, cx).tab_stop(true);
    let colours = cx.colours();
    let over = colour(if look.is_danger { colours.danger } else { colours.accent });
    let (front, front_over) = (colour(colours.fg), colour(colours.on_accent));
    let group = SharedString::from(format!("{id:?}"));
    div()
        .id(id)
        .group(group.clone())
        .role(Role::Button)
        .aria_label(label)
        .track_focus(&focus)
        .relative()
        // A picture under it isn't pressed too.
        .occlude()
        .size(px(22.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if look.is_on { over } else { gpui::black().opacity(0.65) })
        .hover(|it| it.bg(over))
        .cursor_pointer()
        .child(under_pointer())
        .child(
            icon(look.sign)
                .size(px(look.size))
                .text_color(if look.is_on { front_over } else { front })
                .group_hover(group, |it| it.text_color(front_over)),
        )
        .children(ring(&focus, 11., 0., window, cx))
}

impl Render for Tray {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.files.is_empty() {
            return div().into_any_element();
        }
        let files: Vec<_> =
            self.files.clone().iter().map(|file| self.one(file, window, cx)).collect();
        let row = div().id("files").flex().gap(px(8.)).px(px(8.)).pt(px(8.)).children(files);
        let row = sideways("tray", &self.scroll, row, window, cx);
        div().named("tray").child(row).into_any_element()
    }
}
