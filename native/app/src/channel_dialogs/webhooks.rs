//! What lets other programs write in a channel: each has a name, a picture and a secret address (`guild/ChannelWebhooks.jsx`).

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, ImageSource, ObjectFit, Render,
    Role as Part, SharedString, Task, WeakEntity, Window, div, img, prelude::*, px,
};
use voicaw_client::dates::Moment;
use voicaw_client::editor::Field;
use voicaw_client::guilds::{
    LONGEST_WEBHOOK_NAME, Webhook, WebhookChange, WebhookPicture, ask_webhooks, change_webhook,
    create_webhook, delete_webhook,
};
use voicaw_client::server::{Failure, Server};

use super::{is_blank, typed};
use crate::assets::icon;
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::cropper::{Cut, pick_picture};
use crate::form::{framed_on_dialog, small_field};
use crate::form_dialog::{hint, small};
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::pictures::{Small, small as small_picture};
use crate::session::Sessions;
use crate::ui::{colour, icon as sign, text, tip, trouble};

/// How long it says that something's copied.
const COPIED: Duration = Duration::from_millis(1500);
const PICTURE: f32 = 40.;
const LARGE: f32 = 72.;

/// One of them, and what's been changed of it but not saved. That stays while another's open.
struct Row {
    hook: Webhook,
    name: Entity<MessageBox>,
    /// The inner None: none any more.
    picture: Option<Option<Cut>>,
    is_deleting: bool,
    copied: Option<Task<()>>,
    acting: Option<Task<()>>,
    trouble: Option<SharedString>,
}

pub(super) struct Page {
    channel: i64,
    called: String,
    /// None: they haven't come yet.
    rows: Option<Vec<Row>>,
    /// By its id.
    open: Option<String>,
    making: Option<Task<()>>,
    trouble: Option<SharedString>,
}

/// Each webhook's picture, or what's drawn for somebody without one.
fn face(picture: Option<ImageSource>, side: f32) -> AnyElement {
    let nobody = small_picture(Small::Nobody, px(side));
    let instead = nobody.clone();
    img(picture.unwrap_or(nobody))
        .size(px(side))
        .flex_none()
        .rounded_full()
        .object_fit(ObjectFit::Cover)
        .with_fallback(move || {
            img(instead.clone()).size(px(side)).rounded_full().into_any_element()
        })
        .into_any_element()
}

fn own_picture(hook: &Webhook, side: f32) -> Option<ImageSource> {
    let address = hook.avatar_url.clone()?;
    Some(small_picture(Small::Stored(address), px(side)))
}

fn said(failure: &Failure, cx: &App) -> SharedString {
    failure.text(cx.language(), None).into()
}

fn server(cx: &mut App) -> Option<Server> {
    Sessions::of(cx).read(cx).server().cloned()
}

impl Row {
    fn new(hook: Webhook, window: &mut Window, cx: &mut Context<Page>) -> Self {
        let label = cx.t("guildAdmin.webhooks.nameLabel");
        let most = Some(LONGEST_WEBHOOK_NAME);
        let name = small_field(Field::Line, label, "", most, window, cx);
        name.update(cx, |name, cx| name.edit(window, cx, |editor| editor.type_text(&hook.name)));
        cx.observe(&name, |_, _, cx| cx.notify()).detach();
        let id = hook.id.clone();
        cx.subscribe(&name, move |this, _, event, cx| {
            if matches!(event, BoxEvent::Submitted) {
                this.save(&id, cx);
            }
        })
        .detach();
        Self {
            hook,
            name,
            picture: None,
            is_deleting: false,
            copied: None,
            acting: None,
            trouble: None,
        }
    }

    fn change(&self, cx: &App) -> WebhookChange {
        let name = typed(&self.name, cx).trim().to_owned();
        let picture = self.picture.as_ref().map(|picture| {
            picture.as_ref().map(|cut| match &cut.gif {
                Some((file, part)) => WebhookPicture::Moving(file.to_vec(), *part),
                None => WebhookPicture::Cut(cut.file.clone()),
            })
        });
        WebhookChange { name: (name != self.hook.name).then_some(name), picture }
    }

    /// Whether there's something to save.
    fn is_changed(&self, cx: &App) -> bool {
        self.picture.is_some() || typed(&self.name, cx).trim() != self.hook.name
    }

    /// The one that was cut out isn't drawn any more.
    fn set_picture(&mut self, to: Option<Option<Cut>>, cx: &mut App) {
        if let Some(Some(old)) = std::mem::replace(&mut self.picture, to) {
            cx.drop_image(old.picture, None);
        }
    }
}

impl Page {
    pub fn new(channel: i64, called: String, window: &Window, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for row in this.rows.iter_mut().flatten() {
                row.set_picture(None, cx);
            }
        })
        .detach();
        if let Some(server) = server(cx) {
            cx.spawn_in(window, async move |this, cx| {
                let all = ask_webhooks(&server, channel).await;
                // It may have been closed meanwhile.
                let _ = this.update_in(cx, |this, window, cx| {
                    match all {
                        Ok(all) => {
                            let rows = all.into_iter().map(|hook| Row::new(hook, window, cx));
                            this.rows = Some(rows.collect());
                        }
                        Err(why) => this.trouble = Some(said(&why, cx)),
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        Self { channel, called, rows: None, open: None, making: None, trouble: None }
    }

    fn row(&mut self, id: &str) -> Option<&mut Row> {
        self.rows.iter_mut().flatten().find(|row| row.hook.id == id)
    }

    fn make(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (Some(server), channel) = (server(cx), self.channel) else { return };
        let name = cx.t("guildAdmin.webhooks.defaultName");
        self.trouble = None;
        self.making = Some(cx.spawn_in(window, async move |this, cx| {
            let made = create_webhook(&server, channel, &name).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.making = None;
                match made {
                    Ok(hook) => {
                        this.open = Some(hook.id.clone());
                        let row = Row::new(hook, window, cx);
                        this.rows.get_or_insert_default().push(row);
                    }
                    Err(why) => this.trouble = Some(said(&why, cx)),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Asks the server for something about one, and `then` something with its answer.
    fn act<T: 'static, F: Future<Output = Result<T, Failure>> + 'static>(
        &mut self,
        id: &str,
        ask: impl FnOnce(Server) -> F,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let (Some(server), id) = (server(cx), id.to_owned()) else { return };
        let asking = ask(server);
        let Some(row) = self.row(&id) else { return };
        row.trouble = None;
        row.acting = Some(cx.spawn(async move |this, cx| {
            let done = asking.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(row) = this.row(&id) {
                    row.acting = None;
                    row.trouble = done.as_ref().err().map(|why| said(why, cx));
                }
                if let Ok(answer) = done {
                    then(this, answer, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn save(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(row) = self.row(id) else { return };
        if row.acting.is_some() || !row.is_changed(cx) || is_blank(&row.name, cx) {
            return;
        }
        let (change, own) = (row.change(cx), id.to_owned());
        let then = |this: &mut Self, hook: Webhook, cx: &mut Context<Self>| {
            if let Some(row) = this.row(&hook.id) {
                row.hook = hook;
                row.set_picture(None, cx);
            }
        };
        self.act(id, async move |server| change_webhook(&server, &own, &change).await, then, cx);
    }

    fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        let (own, gone) = (id.to_owned(), id.to_owned());
        let then = move |this: &mut Self, (), cx: &mut Context<Self>| {
            if let Some(rows) = &mut this.rows {
                for row in rows.iter_mut().filter(|row| row.hook.id == gone) {
                    row.set_picture(None, cx);
                }
                rows.retain(|row| row.hook.id != gone);
            }
            this.open = None;
        };
        self.act(id, async move |server| delete_webhook(&server, &own).await, then, cx);
    }

    fn copy(&mut self, id: &str, cx: &mut Context<Self>) {
        let (Some(server), id) = (server(cx), id.to_owned()) else { return };
        let Some(row) = self.row(&id) else { return };
        let link = server.place().webhook_link(&row.hook.id, &row.hook.token);
        cx.write_to_clipboard(ClipboardItem::new_string(link));
        row.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(row) = this.row(&id) {
                    row.copied = None;
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn pick(this: &WeakEntity<Self>, id: &str, window: &Window, cx: &mut App) {
        let (saying, cutting) = (this.clone(), this.clone());
        let (id, own) = (id.to_owned(), id.to_owned());
        pick_picture(
            ["guildAdmin.webhooks.pickImage", "guildAdmin.webhooks.tooBig"],
            move |why, cx| {
                // Fails when the dialog's been closed.
                let _ = saying.update(cx, |this, cx| {
                    if let Some(row) = this.row(&id) {
                        row.trouble = why;
                    }
                    cx.notify();
                });
            },
            move |cut, cx| {
                let _ = cutting.update(cx, |this, cx| {
                    if let Some(row) = this.row(&own) {
                        row.set_picture(Some(Some(cut.clone())), cx);
                    }
                    cx.notify();
                });
            },
            window,
            cx,
        );
    }

    /// `.webhook-row`.
    fn line(&self, row: &Row, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let is_open = self.open.as_ref() == Some(&row.hook.id);
        let editor = is_open.then(|| Self::editor(row, window, cx));
        let focus = own_focus(format!("webhook {}", row.hook.id).into(), window, cx).tab_stop(true);
        let date = cx.dates().date(Moment::here(row.hook.created_at * 1000));
        let made = match &row.hook.user {
            Some(maker) => cx.t_with(
                "guildAdmin.webhooks.createdBy",
                &[("date", &date), ("name", &maker.username)],
            ),
            None => cx.t_with("guildAdmin.webhooks.created", &[("date", &date)]),
        };
        let colours = cx.colours();
        let (under, line) = (colour(colours.bg_hover), colour(colours.border_dark));
        let name = SharedString::from(row.hook.name.clone());
        let words = div()
            .flex_1()
            .min_w_0()
            .child(
                div().truncate().font_weight(gpui::FontWeight::SEMIBOLD).child(text(name.clone())),
            )
            .child(small(made.clone(), cx).my(px(4.)));
        let chevron = if is_open { icon::CHEVRON_DOWN } else { icon::CHEVRON_RIGHT };
        let id = row.hook.id.clone();
        let summary = div()
            .id(SharedString::from(format!("webhook {}", row.hook.id)))
            .named_as(|| format!("webhook {name}"))
            .role(Part::Button)
            .aria_label(format!("{name} {made}"))
            .aria_expanded(is_open)
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(10.))
            .px(px(12.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|it| it.bg(under))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open = (!is_open).then(|| id.clone());
                cx.notify();
            }))
            .child(face(own_picture(&row.hook, PICTURE), PICTURE))
            .child(words)
            .child(sign(chevron).flex_none().size(px(16.)).text_color(colour(colours.fg_muted)))
            .children(ring(&focus, 8., 0., window, cx));
        div()
            .rounded(px(8.))
            .border_1()
            .border_color(line)
            .bg(colour(colours.bg_base))
            .child(summary)
            .children(editor)
    }

    /// Its picture, which another's picked with, and what it's called.
    fn editor(row: &Row, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let shown = match &row.picture {
            None => own_picture(&row.hook, LARGE),
            Some(picture) => picture.as_ref().map(|cut| Arc::clone(&cut.picture).into()),
        };
        let focus = own_focus("webhook-picture".into(), window, cx).tab_stop(true);
        let (this, id) = (cx.weak_entity(), row.hook.id.clone());
        let front = colour(cx.colours().fg);
        let picker = div()
            .id("webhook-picture")
            .named("webhook-picture")
            .role(Part::Button)
            .aria_label(cx.t("guildAdmin.webhooks.changePicture"))
            .tooltip(tip(cx.t("guildAdmin.webhooks.changePicture")))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(colour(cx.colours().fg_muted))
            .hover(|it| it.text_color(front))
            .cursor_pointer()
            .on_click(move |_, window, cx| Self::pick(&this, &id, window, cx))
            .child(face(shown, LARGE))
            .child(text(cx.t("guildAdmin.webhooks.change")))
            .children(ring(&focus, 4., 0., window, cx));
        let label = small(cx.t("guildAdmin.webhooks.name"), cx)
            .mt(px(14.))
            .mb(px(6.))
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(gpui::FontWeight::SEMIBOLD);
        let name = framed_on_dialog(&row.name, window, cx).named("webhook-name");
        let name = div().flex_1().min_w_0().child(label).child(name);
        let top = div().flex().items_center().gap(px(16.)).pt(px(8.)).child(picker).child(name);
        let has_new = matches!(row.picture, Some(Some(_)));
        let id = row.hook.id.clone();
        let other = (row.hook.avatar_url.is_some() || has_new).then(|| {
            let says = match has_new {
                true => "guildAdmin.webhooks.undoPicture",
                false => "guildAdmin.webhooks.removePicture",
            };
            let link = Button::new("webhook-no-picture", cx.t(says)).kind(Kind::BlueLink);
            let link = link.size(Size::Bare).called("webhook-no-picture");
            let link = link.on_press(cx.listener(move |this, _, _, cx| {
                if let Some(row) = this.row(&id) {
                    row.set_picture((!has_new).then_some(None), cx);
                }
                cx.notify();
            }));
            div().flex().text_size(px(14.)).line_height(px(21.)).child(link)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pt(px(4.))
            .px(px(12.))
            .pb(px(12.))
            .border_t_1()
            .border_color(colour(cx.colours().border_dark))
            .child(top)
            .children(other)
            .children(row.trouble.clone().map(|why| trouble(why, cx)))
            .child(Self::actions(row, cx))
    }

    /// `.webhook-actions`.
    fn actions(row: &Row, cx: &mut Context<Self>) -> Div {
        /// What's done with it by its id.
        type Does = fn(&mut Page, &str, &mut Context<Page>);
        let is_busy = row.acting.is_some();
        let button = |name: &'static str, words: &'static str, kind: Kind, does: Does| {
            let id = row.hook.id.clone();
            let button = Button::new(name, cx.t(words)).kind(kind).size(Size::Small).called(name);
            button.on_press(cx.listener(move |this, _, _, cx| {
                does(this, &id, cx);
                cx.notify();
            }))
        };
        let asks: Does = |this, id, _| {
            if let Some(row) = this.row(id) {
                row.is_deleting = true;
            }
        };
        let keeps: Does = |this, id, _| {
            if let Some(row) = this.row(id) {
                row.is_deleting = false;
            }
        };
        let says = match row.copied {
            Some(_) => "guildAdmin.webhooks.copied",
            None => "guildAdmin.webhooks.copyUrl",
        };
        let copy = button("copy-webhook", says, Kind::Secondary, Self::copy).icon(icon::COPY);
        let all = div().flex().flex_wrap().items_center().gap(px(8.)).child(copy);
        if row.is_deleting {
            let words = cx.t_with("guildAdmin.webhooks.confirmDelete", &[("name", &row.hook.name)]);
            let delete = button("webhook-delete-now", "common.delete", Kind::Danger, Self::delete);
            return all
                .child(small(words, cx).my(px(4.)))
                .child(button("webhook-keep", "common.cancel", Kind::Secondary, keeps))
                .child(delete.disabled(is_busy));
        }
        let delete = "guildAdmin.webhooks.delete";
        let all = all.child(button("webhook-delete", delete, Kind::DangerLine, asks));
        let save = row.is_changed(cx).then(|| {
            let words = "guildAdmin.webhooks.saveChanges";
            let save = button("webhook-save", words, Kind::Primary, Self::save);
            save.disabled(is_busy || is_blank(&row.name, cx))
        });
        all.children(save)
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let about = cx.t_with("guildAdmin.webhooks.intro", &[("name", &self.called)]);
        let new = Button::new("new-webhook", cx.t("guildAdmin.webhooks.new"))
            .size(Size::Small)
            .icon(icon::PLUS)
            .called("new-webhook")
            .disabled(self.making.is_some())
            .on_press(cx.listener(|this, _, window, cx| this.make(window, cx)));
        let rows = match &self.rows {
            None if self.trouble.is_some() => None,
            None => Some(hint(cx.t("common.loading"), cx)),
            Some(rows) if rows.is_empty() => {
                Some(div().child(hint(cx.t("guildAdmin.webhooks.none"), cx)).into_any_element())
            }
            Some(rows) => {
                let rows: Vec<_> = rows.iter().map(|row| self.line(row, window, cx)).collect();
                let list = div().flex().flex_col().gap(px(8.)).mt(px(12.)).children(rows);
                Some(list.into_any_element())
            }
        };
        div()
            .child(hint(about, cx))
            .child(div().flex().child(new))
            .children(self.trouble.clone().map(|why| trouble(why, cx)))
            .children(rows)
    }
}
