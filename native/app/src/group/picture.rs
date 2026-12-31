//! A group's own picture: another one, or none (`GroupMembers.jsx`).

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Entity, ImageSource, ObjectFit, SharedString, WeakEntity, Window,
    div, img, prelude::*, px,
};
use voicaw_client::chat::Group;

use crate::assets::icon;
use crate::button::{Button, Kind, Size};
use crate::cropper::{Cut, pick_picture};
use crate::form_dialog::{Form, FormDialog, fill_in, hint};
use crate::home::Home;
use crate::look::Looks;
use crate::menu::Picked;
use crate::named::Named;
use crate::ui::{colour, icon};

const PICTURE: f32 = 80.;

struct Picturing {
    group: String,
    before: Option<ImageSource>,
    /// What it's to be. The inner None: nothing.
    new: Option<Option<Cut>>,
}

impl Picturing {
    fn shown(&self) -> Option<ImageSource> {
        match &self.new {
            None => self.before.clone(),
            Some(new) => new.as_ref().map(|cut| Arc::clone(&cut.picture).into()),
        }
    }

    /// The one that was cut out isn't drawn any more.
    fn set(&mut self, new: Option<Cut>, cx: &mut App) {
        if let Some(Some(old)) = self.new.replace(new) {
            cx.drop_image(old.picture, None);
        }
    }
}

fn pick(this: &WeakEntity<FormDialog<Picturing>>, window: &Window, cx: &mut App) {
    let (saying, cutting) = (this.clone(), this.clone());
    pick_picture(
        ["settings.profile.onlyImages", "settings.profile.tooLarge"],
        move |why, cx| {
            // Fails when the dialog's been closed.
            let _ = saying.update(cx, |this, cx| {
                this.trouble = why;
                cx.notify();
            });
        },
        move |cut, cx| {
            let _ = cutting.update(cx, |this, cx| {
                this.form.set(Some(cut.clone()), cx);
                cx.notify();
            });
        },
        window,
        cx,
    );
}

impl Form for Picturing {
    fn button(&self, is_busy: bool, cx: &App) -> SharedString {
        cx.t(if is_busy { "groups.members.pictureSaving" } else { "common.save" })
    }

    fn is_ready(&self, _: &App) -> bool {
        self.new.is_some()
    }

    fn parts(
        &self,
        is_busy: bool,
        _: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> Vec<AnyElement> {
        let colours = cx.colours();
        let shown = self.shown();
        let has_one = shown.is_some();
        let round = div().flex_none().size(px(PICTURE)).rounded_full();
        let picture = match shown {
            Some(picture) => {
                let picture = img(picture).size_full().rounded_full();
                round.child(picture.object_fit(ObjectFit::Cover))
            }
            None => {
                let sign = icon(icon::IMAGE).size(px(28.)).text_color(colour(colours.fg_muted));
                let round = round.flex().items_center().justify_center();
                round.bg(colour(colours.bg_hover)).child(sign)
            }
        };
        let this = cx.weak_entity();
        let upload = Button::new("upload", cx.t("groups.members.uploadPicture"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("upload-picture")
            .disabled(is_busy)
            .on_press(move |_, window, cx| pick(&this, window, cx));
        let remove = has_one.then(|| {
            Button::new("remove", cx.t("common.remove"))
                .kind(Kind::DangerLine)
                .size(Size::Small)
                .called("remove-picture")
                .disabled(is_busy)
                .on_press(cx.listener(|this, _, _, cx| {
                    this.form.set(None, cx);
                    cx.notify();
                }))
        });
        let buttons = div().flex().flex_wrap().gap(px(8.)).child(upload).children(remove);
        let edit = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(picture.named("picture-shown"))
            .child(buttons);
        vec![edit.into_any_element(), hint(cx.t("groups.members.pictureHint"), cx)]
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let group = self.group.clone();
        let file = self.new.as_ref().and_then(|new| Some(new.as_ref()?.file.clone()));
        Home::change_chats(
            async move |chats| chats.set_group_picture(&group, file).await,
            |(), _| {},
            cx,
        )
    }
}

pub fn change_picture(home: &Entity<Home>, group: &Group, window: &mut Window, cx: &mut App) {
    let before = home.read(cx).group_picture(&group.id, px(PICTURE));
    let title = cx.t("groups.members.pictureTitle");
    let group = group.id.clone();
    let make = |_: &mut Window, cx: &mut Context<FormDialog<Picturing>>| {
        cx.on_release(|this, cx| {
            if let Some(Some(cut)) = this.form.new.take() {
                cx.drop_image(cut.picture, None);
            }
        })
        .detach();
        Picturing { group, before, new: None }
    };
    fill_in(title, make, window, cx);
}
