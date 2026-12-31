//! Somebody's card, beside what was pressed: a name or a picture in a chat (`ProfilePopover.jsx`), or a row in a list
//! (`useFloatingCard.js`). It has who they are (`ProfileCard.jsx`), and in a guild also what they are there (`MemberCard.jsx`).

mod apps;
mod doing;
mod member;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, App, AppContext, Bounds, Context, DismissEvent,
    Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, ImageSource, KeyDownEvent,
    MouseDownEvent, ObjectFit, Pixels, Point, Render, Role, ScrollHandle, SharedString, Stateful,
    Task, WeakEntity, Window, anchored, canvas, deferred, div, img, point, prelude::*, px,
    relative,
};
use voicaw_client::directory::{Profile, Status};
use voicaw_client::theme::{Colour, DURATION_BASE, RADIUS_LG, TEXT_MD, TEXT_SM};

use crate::avatar::avatar;
use crate::directs::tag;
use crate::frame::Frame;
use crate::home::Home;
use crate::look::Looks;
use crate::messages::kept_picture;
use crate::named::Named;
use crate::pictures::{Small, small};
use crate::presence::{Behind, Mark, Signed, added, sign_of, status_words, with_sign};
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::title_bar;
use crate::ui::{TEXT, colour, ease_out, lifted, placed, text};

pub const WIDTH: f32 = 340.;
const MARGIN: f32 = 8.;
const BANNER: f32 = 120.;
const PICTURE: f32 = 76.;
/// Round the picture, over the banner's edge.
const RING: f32 = 4.;
/// Those of the smallest letters that are over something.
const LABEL: f32 = 11.;
const HINT: f32 = 13.;

#[derive(Clone, Debug, PartialEq)]
pub enum Who {
    /// `guild`: the one they're looked at in.
    Person { id: i64, guild: Option<i64> },
    /// Nobody with an account: as that message was sent.
    Webhook { name: SharedString, picture: Option<Arc<str>> },
}

/// Where it goes from what was pressed, if there's room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Of the list what was pressed is in, which starts there.
    LeftOf(Pixels),
    Right,
}

/// Where something is, as long as it's drawn there.
pub type Place = Rc<Cell<Bounds<Pixels>>>;

/// Whose card a list has open: pressing them again closes it.
#[derive(Default)]
pub struct Opened {
    card: Option<(i64, WeakEntity<Card>)>,
    /// Where their row is.
    at: Place,
}

impl Opened {
    pub fn is(&self, person: i64) -> bool {
        self.card.as_ref().is_some_and(|(of, card)| *of == person && card.upgrade().is_some())
    }

    /// For their row, while it's open.
    pub fn at(&self) -> &Place {
        &self.at
    }

    /// Their row was pressed, `at` there, in a list that starts at `left`.
    pub fn press<V: 'static>(
        &mut self,
        (person, guild): (i64, Option<i64>),
        at: Bounds<Pixels>,
        left: Pixels,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        if self.is(person) {
            let card = self.card.take().and_then(|(_, card)| card.upgrade());
            if let Some(card) = card {
                card.update(cx, |_, cx| cx.emit(DismissEvent));
            }
            return;
        }
        self.at = Rc::new(Cell::new(at));
        let who = Who::Person { id: person, guild };
        self.card = open(who, &self.at, Side::LeftOf(left), window, cx).map(|card| {
            // Its row looks different until then.
            cx.observe_release(&card, |_, _, cx| cx.notify()).detach();
            (person, card.downgrade())
        });
        cx.notify();
    }
}

pub struct Card {
    home: Entity<Home>,
    who: Who,
    /// Where what was pressed was, and where it is now.
    anchor: Bounds<Pixels>,
    opener: Place,
    side: Side,
    bounds: Place,
    scroll: ScrollHandle,
    focus: FocusHandle,
    member: member::Member,
    apps: Option<apps::Apps>,
    /// What they do goes on, second by second.
    _ticks: Task<()>,
}

impl EventEmitter<DismissEvent> for Card {}

impl Focusable for Card {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Opens one, `beside` what was pressed. Another that's open closes.
pub fn open(
    who: Who,
    opener: &Place,
    side: Side,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<Card>> {
    let home = Home::of(cx)?;
    let frame = window.root::<Frame>().flatten()?;
    let card = cx.new(|cx| Card::new(home, who, opener.clone(), side, cx));
    let shown = card.clone();
    // After the click that asked for it, which gives the keyboard to what was clicked.
    window.defer(cx, move |window, cx| {
        frame.update(cx, |frame, cx| frame.show_card(shown, window, cx));
    });
    Some(card)
}

/// Where its top left corner goes. The toolkit moves it up as far as its height needs.
fn place(anchor: Bounds<Pixels>, side: Side, window: gpui::Size<Pixels>) -> Point<Pixels> {
    let (wide, margin) = (px(WIDTH), px(MARGIN));
    let last = window.width - wide - margin;
    let (left, top) = match side {
        Side::LeftOf(list) if list - margin - wide >= margin => {
            (list - margin - wide, anchor.top())
        }
        Side::LeftOf(_) => ((window.width - wide) / 2., anchor.bottom() + margin),
        Side::Right if anchor.right() + margin <= last => (anchor.right() + margin, anchor.top()),
        Side::Right => (anchor.left().min(last), anchor.bottom() + margin),
    };
    point(left.max(margin), top.max(margin + px(title_bar::HEIGHT)))
}

/// Over a part of it.
fn label(words: SharedString, cx: &App) -> Div {
    div()
        .mb(px(4.))
        .text_size(px(LABEL))
        .line_height(relative(1.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(cx.colours().fg_muted))
        .child(text(words))
}

fn hint(words: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .my(px(4.))
        .text_size(px(HINT))
        .line_height(relative(1.5))
        .text_color(colour(cx.colours().fg_muted))
        .child(text(words))
}

fn section(cx: &App) -> Div {
    let line = colour(cx.colours().border_dark);
    div().mt(px(10.)).pt(px(8.)).border_t_1().border_color(line)
}

/// `wide`: as it is. The toolkit would give a picture its own shape, whatever is asked for besides.
fn banner(picture: Option<ImageSource>, shade: Colour, wide: Pixels) -> Div {
    let round = px(RADIUS_LG - 1.);
    let picture = picture.map(|picture| {
        img(picture)
            .size_full()
            .aspect_ratio(wide / px(BANNER))
            .rounded_t(round)
            .object_fit(ObjectFit::Cover)
    });
    div().h(px(BANNER)).rounded_t(round).bg(colour(shade)).children(picture)
}

impl Card {
    fn new(
        home: Entity<Home>,
        who: Who,
        opener: Place,
        side: Side,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&home, |this, _, cx| {
            this.ask_earned(cx);
            cx.notify();
        })
        .detach();
        let ticks = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let told = this.update(cx, |this: &mut Self, cx| {
                    if this.has_times(cx) {
                        cx.notify();
                    }
                });
                if told.is_err() {
                    return;
                }
            }
        });
        let mut this = Self {
            home,
            who,
            anchor: opener.get(),
            opener,
            side,
            bounds: Rc::default(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            member: member::Member::default(),
            apps: None,
            _ticks: ticks,
        };
        this.ask_earned(cx);
        this.ask_apps(cx);
        this
    }

    /// Before whatever's there hears of it. `anchor`: that opens and closes it itself.
    fn pressed(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        // One of its own menus.
        let has_menu =
            window.root::<Frame>().flatten().is_some_and(|frame| frame.read(cx).has_menu());
        if !has_menu && !self.bounds.get().contains(&at) && !self.opener.get().contains(&at) {
            cx.emit(DismissEvent);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        cx.stop_propagation();
        if self.stop_adding(cx) {
            window.focus(&self.focus, cx);
        } else {
            cx.emit(DismissEvent);
        }
    }

    fn person(
        &self,
        id: i64,
        guild: Option<i64>,
        cx: &mut Context<Self>,
    ) -> (Div, Vec<AnyElement>) {
        let sessions = Sessions::of(cx);
        let store = sessions.read(cx).config().s3_endpoint.clone();
        let home = self.home.read(cx);
        let directory = home.directory();
        let profile = directory.profile(id).cloned().unwrap_or_default();
        let (status, last_online) = (directory.status(id), directory.last_online(id));
        drop(directory);
        let shade = guild.and_then(|guild| home.guilds().shade(guild, id));
        let colours = cx.colours();
        let own = profile.banner_color.and_then(|own| u32::try_from(own).ok()).map(Colour::solid);
        let picture = profile.banner.as_ref().filter(|_| !store.is_empty()).map(|banner| {
            let address = format!("{store}/profile-pics/{id}/banner-{banner}.webp");
            small(Small::Stored(address), px(WIDTH))
        });
        // Less than the card, beside a bar to scroll with.
        let wide = match self.scroll.bounds().size.width {
            Pixels::ZERO => px(WIDTH - 2.),
            wide => wide,
        };
        let top = banner(picture, own.unwrap_or(colours.accent_soft), wide);

        let face = home.picture(id, px(PICTURE), &store);
        let face = avatar(id, profile.username.clone(), face, px(PICTURE));
        let how = Signed {
            side: PICTURE,
            mark: Mark::Card,
            sign: sign_of(status, colours),
            opacity: 1.,
            behind: Behind { shade: colour(colours.bg_elevated), under: None },
        };
        let says = {
            let home = self.home.clone();
            move |cx: &mut App| {
                let directory = home.read(cx).directory();
                let (status, last) = (directory.status(id), directory.last_online(id));
                drop(directory);
                status_words(status, last, cx)
            }
        };
        let face = with_sign(face, how, says, cx);
        let colours = cx.colours();
        let presence = match status {
            Status::Online | Status::Mobile => colours.online,
            Status::Idle => colours.action_text,
            Status::Offline => colours.fg_muted,
        };
        let name = Self::name(profile.name().to_owned().into(), shade, cx);
        let username = div()
            .text_size(px(HINT))
            .line_height(relative(1.5))
            .child(text(profile.username.clone()));
        let presence = div()
            .text_size(px(TEXT_SM))
            .line_height(relative(1.5))
            .text_color(colour(presence))
            .child(text(status_words(status, last_online, cx)));
        let names = div().min_w_0().max_w_full().child(name).child(username).child(presence);

        let mut under = vec![Self::top(face.into_any_element(), names, cx).into_any_element()];
        under.extend(Self::own_words(&profile, &store).map(IntoElement::into_any_element));
        under.extend(self.doing(id, cx));
        under.extend(profile.bio.as_ref().map(|bio| {
            let bio =
                div().text_size(px(TEXT_MD)).line_height(relative(1.5)).child(text(bio.clone()));
            section(cx).child(label(cx.t("app.profile.aboutMe"), cx)).child(bio).into_any_element()
        }));
        (top, under)
    }

    fn name(name: SharedString, shade: Option<Colour>, cx: &App) -> Div {
        div()
            .text_size(px(18.))
            .line_height(relative(1.2))
            .font_weight(FontWeight::BOLD)
            .text_color(colour(shade.unwrap_or(cx.colours().fg)))
            .child(text(name))
    }

    /// The picture over the banner's edge, and what's under it.
    fn top(face: AnyElement, names: Div, cx: &App) -> Div {
        let behind = colour(cx.colours().bg_elevated);
        // Lies behind the picture, as a ring isn't drawn over what's inside of it.
        let round = div().absolute().inset(px(-RING)).rounded_full().bg(behind);
        let face = div().relative().flex_none().size(px(PICTURE)).child(round).child(face);
        div()
            .relative()
            .mt(px(-40.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(6.))
            .child(face)
            .child(names)
    }

    fn own_words(profile: &Profile, store: &str) -> Option<Div> {
        let (words, emoji) = (&profile.custom_status, &profile.custom_status_emoji);
        if words.is_none() && emoji.is_none() {
            return None;
        }
        let side = px(TEXT_MD * 1.25);
        let emoji = emoji.as_ref().map(|emoji| {
            let picture = kept_picture(emoji, side, &|id| added(id, side, store))();
            div().flex_none().h(px(TEXT_MD * 1.5)).flex().items_center().mr(px(4.)).child(picture)
        });
        let words = words.as_ref().map(|words| div().min_w_0().child(text(words.clone())));
        let all = div().mt(px(10.)).flex().items_start().text_size(px(TEXT_MD));
        Some(all.line_height(relative(1.5)).children(emoji).children(words))
    }

    fn webhook(
        name: &SharedString,
        picture: Option<&Arc<str>>,
        cx: &App,
    ) -> (Div, Vec<AnyElement>) {
        let colours = cx.colours();
        let nobody = small(Small::Nobody, px(PICTURE));
        let picture = picture.map(|url| small(Small::Site(url.to_string()), px(PICTURE)));
        let broken = nobody.clone();
        let face = img(picture.unwrap_or(nobody))
            .size(px(PICTURE))
            .rounded_full()
            .object_fit(ObjectFit::Cover)
            .with_fallback(move || {
                img(broken.clone()).size(px(PICTURE)).rounded_full().into_any_element()
            });
        let face = div().relative().child(face).into_any_element();
        let tag = tag(cx.t("chat.message.webhookTag"), colours)
            .id("tag")
            .flex_none()
            .tooltip(crate::ui::tip(cx.t("chat.message.webhookTitle")));
        let names = div()
            .max_w_full()
            .min_h(px(23.6))
            .flex()
            .items_center()
            .gap(px(4.))
            .child(Self::name(name.clone(), None, cx).min_w_0())
            .child(tag);
        let about = div().text_size(px(TEXT_MD)).line_height(relative(1.5));
        let about = section(cx).child(about.child(text(cx.t("app.profile.webhookAbout"))));
        let under = vec![Self::top(face, names, cx).into_any_element(), about.into_any_element()];
        (banner(None, colours.accent_soft, px(WIDTH)), under)
    }
}

impl Render for Card {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (says, (top, under)) = match self.who.clone() {
            Who::Webhook { name, picture } => {
                let inside = Self::webhook(&name, picture.as_ref(), cx);
                (cx.t_with("app.profile.profileOf", &[("name", &name)]), inside)
            }
            Who::Person { id, guild } => {
                let name = self.home.read(cx).directory().name(id).to_owned();
                let (top, mut under) = self.person(id, guild, cx);
                under.extend(
                    guild.map(|guild| self.member((guild, id), window, cx)).unwrap_or_default(),
                );
                (cx.t_with("app.profile.profileOf", &[("name", &name)]), (top, under))
            }
        };
        let this = cx.weak_entity();
        let presses = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |press: &MouseDownEvent, phase, window, cx| {
                    if phase.capture() {
                        // Gone with the card.
                        let _ =
                            this.update(cx, |this, cx| this.pressed(press.position, window, cx));
                    }
                });
            },
        );
        let colours = cx.colours();
        let (front, behind, line) =
            (colour(colours.fg), colour(colours.bg_elevated), colour(colours.border_dark));
        let shadow = lifted(colours);
        let room = window.viewport_size();
        let inside =
            div().id("inside").child(top).child(div().px(px(16.)).pb(px(14.)).children(under));
        let highest = room.height - px(2. * MARGIN + title_bar::HEIGHT);
        let inside: Stateful<Div> = scrolls(
            "card-inside",
            &self.scroll,
            Bar::Page,
            inside.max_h(highest - px(2.)),
            window,
            cx,
        );
        let card = div()
            .id("card")
            .named("card")
            .role(Role::Dialog)
            .aria_label(says)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .occlude()
            .w(px(WIDTH).min(room.width - px(2. * MARGIN)))
            .max_h(highest)
            .border_1()
            .border_color(line)
            .rounded(px(RADIUS_LG))
            .bg(behind)
            .text_color(front)
            .text_size(px(TEXT))
            .shadow(shadow)
            .child(placed(&self.bounds))
            .child(inside)
            .child(presses)
            .with_animation(
                "comes",
                Animation::new(Duration::from_secs_f32(DURATION_BASE / 1000.))
                    .with_easing(ease_out),
                |it, done| it.opacity(done).top(px(4. * (1. - done))),
            );
        let at = place(self.anchor, self.side, room);
        let over =
            anchored().position(at).anchor(Anchor::TopLeft).snap_to_window_with_margin(px(MARGIN));
        deferred(over.child(div().relative().child(card))).with_priority(1)
    }
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    #[test]
    fn a_card_goes_where_there_is_room() {
        let anchor = |left: f32, top: f32| Bounds {
            origin: point(px(left), px(top)),
            size: size(px(40.), px(20.)),
        };
        let window = size(px(1000.), px(700.));
        let at = |anchor, side| {
            let at = place(anchor, side, window);
            (f32::from(at.x), f32::from(at.y))
        };
        assert_eq!(at(anchor(100., 50.), Side::Right), (148., 50.));
        // Under it, and within the window.
        assert_eq!(at(anchor(700., 50.), Side::Right), (652., 78.));
        assert_eq!(at(anchor(769., 50.), Side::LeftOf(px(760.))), (412., 50.));
        // No room beside the list.
        assert_eq!(at(anchor(309., 50.), Side::LeftOf(px(300.))), (330., 78.));
        assert_eq!(at(anchor(100., 5.), Side::Right), (148., 40.));
    }
}
