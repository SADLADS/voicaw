//! A voice channel's page (`guild/VoiceChannelView.jsx`): whoever's in it as tiles, with their cameras and screens once we're in
//! it too, and joining it, or what's pressed while we are.

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle,
    Focusable, FontWeight, KeystrokeEvent, Pixels, Render, Role, ScrollHandle, SharedString,
    Size as Room, Stateful, WeakEntity, Window, canvas, div, prelude::*, px, relative,
};
use voicaw_client::guilds::{Channel, InVoice};
use voicaw_client::permissions::Permissions;
use voicaw_client::tile_fit::{GAP, LEAST, tile_width};
use voicaw_client::watch_party::Party;

use super::controls::{
    HoldToTalk, Shades, Size, button, camera, join, screen, sign, toggles, troubles,
};
use super::face::Face;
use super::people::{HasPeople, People, connected};
use super::room::{Now, Stage};
use super::{Calling, in_voice, streams};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::card::Card;
use crate::home::Home;
use crate::look::Looks;
use crate::messages::reactions::kept_picture;
use crate::named::Named;
use crate::presence::added;
use crate::scroll::{Bar, scrolls, sideways};
use crate::session::Sessions;
use crate::soundboard::{SHOWN, SoundboardButton};
use crate::ui::{Moves, colour, ease, falls, moving, text};
use crate::watch_party::{self, Closed, Side, WatchParty};

/// Around the tiles.
const AROUND: f32 = 16.;
/// The same in a row, under something large.
const AROUND_ROW: f32 = 12.;
/// How wide somebody is in one, and a camera.
const IN_ROW: f32 = 140.;
const CAMERA_IN_ROW: f32 = 160.;
/// Of all the room for tiles, what whoever has no camera on takes at most.
const WITHOUT_CAMERA: f32 = 0.3;
const ROUND: f32 = 8.;
const SPEAKS: Moves =
    Moves { lasts: std::time::Duration::from_millis(100), ease: [0.25, 0.1, 0.25, 1.] };

pub struct ChannelPage {
    home: Entity<Home>,
    calling: Entity<Calling>,
    guild: i64,
    channel: i64,
    people: People,
    hold_to_talk: Entity<HoldToTalk>,
    soundboard: Entity<SoundboardButton>,
    watch_party: Option<Entity<WatchParty>>,
    /// It was opened here, or something has been on since: then it stays when that's over.
    is_watching: bool,
    /// Beside its player.
    beside: Option<Entity<Side>>,
    /// It was pressed here to join: why that failed is said here too.
    has_tried: bool,
    /// Somebody's, while it's open.
    card: WeakEntity<Card>,
    tiles: ScrollHandle,
    others: ScrollHandle,
    focus: FocusHandle,
}

/// Where somebody's tile is.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    /// Among everybody's, without any camera.
    Grid,
    /// Under something large.
    Row,
    /// Under the cameras.
    Under,
    /// Of a camera, as wide as this.
    Camera(f32),
}

/// How somebody's emoji comes and goes (`voice-tile-effect`).
struct Pops {
    seen: f32,
    down: f32,
    size: f32,
}

impl Pops {
    /// `gone`: how much of its time, from 0 to 1.
    fn at(gone: f32) -> Self {
        // From one of the times to the next, as `ease-out` goes.
        let part = |from: f32, to: f32| {
            ease([0., 0., 0.58, 1.], ((gone - from) / (to - from)).clamp(0., 1.))
        };
        let (comes, settles) = (part(0., 0.1), part(0.1, 0.2));
        Self {
            seen: if gone < 0.1 { comes } else { 1. - part(0.8, 1.) },
            down: 8. * (1. - comes) - 6. * part(0.2, 1.),
            size: 0.6 + 0.55 * comes - 0.15 * settles,
        }
    }
}

/// What's shown.
struct Seen {
    channel: Channel,
    /// We're in it, or about to be.
    is_here: bool,
    /// Once we're connected.
    now: Option<Now>,
}

impl HasPeople for ChannelPage {
    fn people(&mut self) -> &mut People {
        &mut self.people
    }
}

/// What's in all the room there is, made once it's known how much that is.
fn fitted(
    page: Entity<ChannelPage>,
    make: fn(&mut ChannelPage, Room<Pixels>, &mut Window, &mut Context<ChannelPage>) -> AnyElement,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let mut inside = page.update(cx, |page, cx| make(page, bounds.size, window, cx));
            inside.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
            inside
        },
        |_, mut inside, window, cx| inside.paint(window, cx),
    )
    .size_full()
}

impl ChannelPage {
    pub fn new(
        home: Entity<Home>,
        calling: Entity<Calling>,
        (guild, channel): (i64, i64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&home, window, |this, _, window, cx| this.changed(window, cx)).detach();
        cx.observe_in(&calling, window, |this, _, window, cx| this.changed(window, cx)).detach();
        cx.observe_keystrokes(Self::key).detach();
        let hold_to_talk = cx.new(|cx| HoldToTalk::new(calling.clone(), Size::Round, window, cx));
        let sounds = (home.clone(), calling.clone());
        let soundboard = cx.new(|cx| SoundboardButton::new(sounds.0, sounds.1, Size::Round, cx));
        // Whose sound it is.
        if let Some(played) = home.read(cx).soundboard().cloned() {
            cx.observe(&played, |_, _, cx| cx.notify()).detach();
        }
        let watch_party = home.read(cx).watch_party().cloned();
        if let Some(watch) = &watch_party {
            watch.update(cx, |watch, cx| watch.open((guild, channel), cx));
            cx.observe_in(watch, window, |this, _, window, cx| this.changed(window, cx)).detach();
            let (watch, page) = (watch.downgrade(), cx.entity_id());
            cx.on_release(move |_, cx| {
                // It may be gone too.
                let _ = watch.update(cx, |watch, cx| watch.has_place(page, false, cx));
            })
            .detach();
        }
        let beside = watch_party.clone().map(|watch| {
            let home = home.clone();
            cx.new(|cx| Side::new(watch, home, (guild, channel), window, cx))
        });
        if let Some(beside) = &beside {
            cx.subscribe(beside, |this, _, _: &Closed, cx| {
                this.is_watching = false;
                cx.notify();
            })
            .detach();
        }
        let mut this = Self {
            people: People::new(home.clone(), calling.clone(), cx),
            home,
            calling,
            guild,
            channel,
            hold_to_talk,
            soundboard,
            watch_party,
            is_watching: false,
            beside,
            has_tried: false,
            card: WeakEntity::new_invalid(),
            tiles: ScrollHandle::new(),
            others: ScrollHandle::new(),
            focus: cx.focus_handle(),
        };
        this.changed(window, cx);
        this
    }

    pub fn channel(&self) -> i64 {
        self.channel
    }

    fn is_here(&self, cx: &App) -> bool {
        self.calling.read(cx).channel().is_some_and(|at| at.channel == self.channel)
    }

    /// How it is while we're in it.
    fn now(&self, cx: &App) -> Option<Now> {
        let calling = self.calling.read(cx);
        let at = calling.channel().filter(|at| at.channel == self.channel)?;
        calling.now().filter(|now| now.call == at.room())
    }

    fn seen(&self, cx: &App) -> Option<Seen> {
        let guilds = self.home.read(cx).guilds();
        let channel = guilds.layout(self.guild)?.channel(self.channel)?.clone();
        let now = self.now(cx).filter(|now| connected(Some(now)).is_some());
        Some(Seen { channel, is_here: self.is_here(cx), now })
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inside = self.seen(cx).map(|seen| seen.channel.voice).unwrap_or_default();
        let inside = inside.into_iter().map(|one| one.user_id).collect();
        let here = (self.is_here(cx), self.now(cx));
        let is_here = here.0;
        self.is_watching |= is_here && self.party(cx).is_some();
        self.people.follow(inside, (here.0, here.1.as_ref()), window, cx);
        cx.notify();
    }

    /// What's on here.
    fn party(&self, cx: &App) -> Option<Party> {
        self.watch_party.as_ref()?.read(cx).party(self.channel).cloned()
    }

    /// It has the page, unless a screen or a camera does.
    fn shows_party(&self, cx: &App) -> bool {
        let has_one = self.is_watching || self.party(cx).is_some();
        self.is_here(cx) && has_one && self.people.stage.is_none()
    }

    fn watch_together(
        &mut self,
        room: Room<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (Some(seen), Some(watch), Some(beside)) =
            (self.seen(cx), &self.watch_party, &self.beside)
        else {
            return div().into_any_element();
        };
        let what = (self.channel, seen.channel.my_permissions);
        watch_party::shows((watch, beside), what, room, window, cx).into_any_element()
    }

    fn watch_together_button(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        self.watch_party.as_ref()?;
        let is_shown = self.shows_party(cx);
        // There's no closing it while something's on.
        let is_fixed = self.party(cx).is_some() && self.people.stage.is_none();
        let colours = cx.colours();
        let front = colour(if is_shown { colours.online } else { colours.fg });
        let shades = Shades {
            front,
            behind: Some(colour(colours.bg_elevated)),
            front_under: front,
            behind_under: colour(colours.bg_elevated_hover),
        };
        let press = cx.listener(move |this, _: &ClickEvent, _, cx| {
            if this.people.stage.is_some() {
                this.calling.update(cx, |calling, cx| {
                    calling.focus(None, cx);
                    calling.watch(None, cx);
                });
            } else if !is_fixed {
                this.is_watching = !this.is_watching;
            }
            cx.notify();
        });
        let label = cx.t("voice.watchParty.title");
        let sign = ("watch-together", icon::CLAPPERBOARD);
        let it = button(sign, label, Size::Round, shades, press, window, cx);
        Some(it.aria_toggled(is_shown.into()).when(is_fixed, Styled::cursor_default))
    }

    fn key(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.now(cx);
        self.people.key(event, connected(now.as_ref()), window, cx);
    }

    fn name(&self, person: i64, cx: &App) -> SharedString {
        self.home.read(cx).directory().name(person).to_owned().into()
    }

    /// Of whoever's screen or camera it is.
    fn name_of(&self, who: &str, cx: &App) -> SharedString {
        who.parse().map_or_else(|_| cx.t("calls.group.someone"), |id| self.name(id, cx))
    }

    fn tile(
        &self,
        one: &InVoice,
        spot: Spot,
        seen: &Seen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = one.user_id;
        let (known, now) = (id.to_string(), seen.now.as_ref());
        let is_speaking = now.is_some_and(|now| now.speaking.contains(&known));
        let shares = now.is_some_and(|now| now.shares(&known));
        let is_watched = self.calling.read(cx).looking().watching() == Some(known.as_str());
        let name = self.name(id, cx);
        let is_large = self.people.is_large(id, cx);
        let show = self.people.cameras.get(&id);
        let state = match spot {
            _ if is_large => "large",
            _ if show.is_some() => "seen",
            _ if is_speaking => "talking",
            _ => "here",
        };
        let how = InVoice {
            self_stream: one.self_stream || shares,
            self_video: one.self_video && show.is_none(),
            ..one.clone()
        };
        let shade = if show.is_some() { gpui::white() } else { colour(cx.colours().fg_muted) };
        // As high as a line.
        let signs = in_voice::signs(&how, shade, &self.home, cx);
        let signs = signs.map(|signs| signs.text_size(px(12.)).min_h(px(18.)));
        let watch = (shares && !is_watched).then(|| self.watch_button(&known, &name, window, cx));
        let shade = self.home.read(cx).guilds().shade(self.guild, id).map(colour);
        let called = text(name.clone());
        let tile = match show {
            Some(show) => {
                let wide = if let Spot::Camera(wide) = spot { wide } else { CAMERA_IN_ROW };
                let looks = (wide, is_speaking);
                let tile = streams::camera(show, (id, &name), looks, &self.home, window, cx);
                let words = || {
                    let it = div().px(px(8.)).py(px(2.)).rounded(px(4.));
                    it.bg(gpui::black().opacity(0.6)).text_color(gpui::white())
                };
                let corner = || div().absolute().bottom(px(6.)).flex();
                let called = words()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(shade.unwrap_or(gpui::white()))
                    .child(called);
                let signs = signs.map(|signs| corner().right(px(6.)).child(words().child(signs)));
                let watch = watch.map(|watch| {
                    let middle = div().absolute().inset_0().flex();
                    middle.items_center().justify_center().child(watch)
                });
                tile.when(spot == Spot::Row, |it| it.h_auto().min_h(px(wide * 9. / 16.)))
                    .child(corner().left(px(6.)).right(px(6.)).child(called))
                    .children(signs)
                    .children(watch)
            }
            None => {
                let side = match spot {
                    Spot::Row => 40.,
                    Spot::Under => 28.,
                    _ => 72.,
                };
                let looks = Face { side, ring: 0., is_speaking: false };
                let picture = self.picture(id, &name, looks, window, cx);
                let colours = cx.colours();
                let (online, accent) = (colour(colours.online), colour(colours.accent));
                let to = if is_speaking { 1. } else { 0. };
                let there = moving(("speaks", id.unsigned_abs()), to, SPEAKS, window, cx);
                let line = if is_large && !is_speaking { accent } else { online.opacity(there) };
                let tile = div()
                    .relative()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .rounded(px(ROUND))
                    .bg(colour(colours.bg_elevated));
                let tile = match spot {
                    Spot::Row => {
                        let tile = tile.flex_none().w(px(IN_ROW)).flex_col();
                        tile.gap(px(6.)).py(px(10.)).px(px(8.))
                    }
                    Spot::Under => {
                        let tile = tile.gap(px(8.)).py(px(6.));
                        tile.max_w_full().pl(px(8.)).pr(px(12.))
                    }
                    _ => tile.flex_col().gap(px(10.)).pt(px(20.)).px(px(12.)).pb(px(14.)),
                };
                let ring = div().absolute().inset_0().rounded(px(ROUND)).border_2();
                let called = div()
                    .max_w_full()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .when_some(shade, Styled::text_color)
                    .child(called);
                tile.child(picture)
                    .child(called)
                    .children(signs)
                    .children(watch)
                    .child(ring.border_color(line))
            }
        };
        let played = seen.is_here.then(|| self.played(id, cx)).flatten();
        let tile = tile.children(played);
        let tile = tile.id(("tile", id.unsigned_abs())).named_as(|| format!("tile {state} {name}"));
        if !seen.is_here || !self.people.can_press(id, cx) {
            return tile.role(Role::ListItem).aria_label(name).into_any_element();
        }
        // The pointer's still over it when their card is open.
        let looks = (ROUND, self.card.upgrade().is_none());
        self.people.pressed(tile, (id, name), looks, window, cx).into_any_element()
    }

    /// The emoji of a sound they've just played, for a moment.
    fn played(&self, person: i64, cx: &mut Context<Self>) -> Option<AnyElement> {
        const SIDE: f32 = 36.;
        let store = Sessions::of(cx).read(cx).config().s3_endpoint.clone();
        let effect = self.home.read(cx).soundboard()?.read(cx).effect(self.channel, person)?;
        let (emoji, comes) = (effect.emoji.clone(), ("played", effect.number));
        let colours = cx.colours();
        let (behind, front) = (colour(colours.popup), colour(colours.accent_text));
        let shadow = falls(colours.popup_shadow, 2., 8.);
        // As large as `size` times what it is once it's there.
        let drawn = move |size: f32| {
            let emoji = match &emoji {
                Some(emoji) => {
                    let added = |id: &str| added(id, px(22.), &store);
                    kept_picture(emoji, px(22. * size), &added)()
                }
                None => div().child(sign(icon::MUSIC, 16. * size).text_color(front)),
            };
            div()
                .flex_none()
                .size(px(SIDE * size))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(behind)
                .shadow(vec![shadow.clone()])
                .child(emoji)
        };
        let place = div()
            .named_as(|| format!("sound of {}", self.name(person, cx)))
            .absolute()
            .top(px(8.))
            .right(px(8.))
            .size(px(SIDE))
            .flex()
            .items_center()
            .justify_center();
        if cx.reduce_motion() {
            return Some(place.child(drawn(1.)).into_any_element());
        }
        let animation = Animation::new(SHOWN);
        let shown = place.with_animation(comes, animation, move |it, gone| {
            let Pops { seen, down, size } = Pops::at(gone);
            it.opacity(seen).top(px(8. + down)).child(drawn(size))
        });
        Some(shown.into_any_element())
    }

    /// Pressing it opens their card.
    fn picture(
        &self,
        person: i64,
        name: &SharedString,
        looks: Face,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let this = cx.weak_entity();
        let opened = move |card: &Entity<Card>, cx: &mut App| {
            let opened = this.update(cx, |this, cx| {
                cx.observe_release(card, |_, _, cx| cx.notify()).detach();
                this.card = card.downgrade();
                cx.notify();
            });
            // The page is gone, and the card stays.
            drop(opened);
        };
        let picture = in_voice::picture((person, name), looks, &self.home, opened, window, cx);
        picture.named_as(|| format!("picture on tile {name}"))
    }

    fn watch_button(
        &self,
        who: &str,
        name: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = SharedString::from(format!("watch {who}"));
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
        let label = cx.t("guilds.voice.watchStream");
        let colours = cx.colours();
        let under = colour(colours.accent_hover);
        let (calling, who) = (self.calling.clone(), who.to_owned());
        div()
            .id(id)
            .named_as(|| format!("watch {name}"))
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&focus)
            .relative()
            .flex_none()
            .px(px(12.))
            .py(px(6.))
            .rounded(px(4.))
            .bg(colour(colours.accent))
            .hover(move |it| it.bg(under))
            .text_color(colour(colours.on_accent))
            .text_size(px(13.))
            .line_height(relative(1.5))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .on_click(move |_: &ClickEvent, _, cx| {
                // Not how loud they are, nor their camera.
                cx.stop_propagation();
                calling.update(cx, |calling, cx| calling.watch(Some(&who), cx));
            })
            .child(text(label))
            .children(ring(&focus, 4., 0., window, cx))
    }

    /// The screen that's watched while a camera is large.
    fn small(
        &self,
        wide: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let (who, show) = self.people.small.as_ref()?;
        let is_ours = self.now(cx).is_some_and(|now| now.me == *who);
        let of = (self.name_of(who, cx), is_ours);
        let small = streams::small(show, of, &self.calling, window, cx);
        Some(small.flex_none().w(px(wide)).min_h(px(wide * 9. / 16.)))
    }

    /// Everybody in a row, whoever's camera is on first.
    fn row(&self, seen: &Seen, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let small = self.small(CAMERA_IN_ROW, window, cx).map(IntoElement::into_any_element);
        let (with, without) = self.by_camera(seen);
        let tiles = with.into_iter().chain(without);
        let tiles: Vec<_> = tiles.map(|one| self.tile(one, Spot::Row, seen, window, cx)).collect();
        let row = div()
            .id("row")
            .named("voice-row")
            .role(Role::List)
            .aria_label(cx.t_with("guilds.voice.inChannel", &[("name", &seen.channel.name)]))
            .w_full()
            .flex()
            // What's around them isn't of what scrolls: that would count twice.
            .child(
                div()
                    .flex_none()
                    .p(px(AROUND_ROW))
                    .flex()
                    .gap(px(GAP))
                    .children(small)
                    .children(tiles),
            );
        sideways("voice-row", &self.tiles, row, window, cx).flex_none()
    }

    fn by_camera<'a>(&self, seen: &'a Seen) -> (Vec<&'a InVoice>, Vec<&'a InVoice>) {
        let people = seen.channel.voice.iter();
        people.partition(|one| self.people.cameras.contains_key(&one.user_id))
    }

    /// Everybody, without anything large.
    fn everybody(
        &mut self,
        room: Room<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(seen) = self.seen(cx) else { return div().into_any_element() };
        let label = cx.t_with("guilds.voice.inChannel", &[("name", &seen.channel.name)]);
        let (with, without) = self.by_camera(&seen);
        if !with.is_empty() || self.people.small.is_some() {
            let tiles = without.into_iter();
            let tiles: Vec<_> =
                tiles.map(|one| self.tile(one, Spot::Under, &seen, window, cx)).collect();
            let under = (!tiles.is_empty()).then(|| {
                let tiles = div()
                    .id("under")
                    .w_full()
                    .px(px(AROUND))
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(8.))
                    .children(tiles);
                let tiles = scrolls("voice-under", &self.others, Bar::Page, tiles, window, cx);
                tiles.flex_none().max_h(room.height * WITHOUT_CAMERA)
            });
            let cameras = fitted(cx.entity(), Self::with_cameras);
            return div()
                .id("voice-tiles")
                .role(Role::Group)
                .aria_label(label)
                .size_full()
                .flex()
                .flex_col()
                .gap(px(GAP))
                .child(div().flex_1().min_h_0().child(cameras))
                .children(under)
                .into_any_element();
        }
        let wide = f32::from(room.width) - 2. * AROUND;
        let columns = ((wide + GAP) / (LEAST + GAP)).floor().clamp(1., 100.);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a whole number from 1 to 100"
        )]
        let columns = columns as u16;
        let tiles: Vec<_> =
            without.into_iter().map(|one| self.tile(one, Spot::Grid, &seen, window, cx)).collect();
        let tiles = div().grid().grid_cols(columns).gap(px(GAP)).children(tiles);
        self.in_middle(tiles, label, room, window, cx)
    }

    fn with_cameras(
        &mut self,
        room: Room<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(seen) = self.seen(cx) else { return div().into_any_element() };
        let (with, _) = self.by_camera(&seen);
        let count = with.len() + usize::from(self.people.small.is_some());
        let inside = |length: Pixels| f32::from(length) - 2. * AROUND;
        let count = u16::try_from(count).unwrap_or(u16::MAX);
        let wide = tile_width(inside(room.width), inside(room.height), count);
        let small = self.small(wide, window, cx).map(IntoElement::into_any_element);
        let spot = Spot::Camera(wide);
        let cameras: Vec<_> =
            with.into_iter().map(|one| self.tile(one, spot, &seen, window, cx)).collect();
        let tiles = div().flex().flex_wrap().justify_center().gap(px(GAP));
        let tiles = tiles.children(small).children(cameras);
        let label = cx.t_with("guilds.voice.inChannel", &[("name", &seen.channel.name)]);
        self.in_middle(tiles, label, room, window, cx)
    }

    /// In the middle, and scrolled once there isn't room for all of them.
    fn in_middle(
        &self,
        tiles: Div,
        label: SharedString,
        room: Room<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let inside = div()
            .w_full()
            .min_h(room.height)
            .p(px(AROUND))
            .flex()
            .flex_col()
            .justify_center()
            .child(tiles);
        let all = div().id("tiles").role(Role::List).aria_label(label).size_full().child(inside);
        let all = scrolls("voice-tiles", &self.tiles, Bar::Page, all, window, cx);
        div()
            .size_full()
            .text_color(colour(cx.colours().fg))
            .child(all.size_full())
            .into_any_element()
    }

    /// What's large and in its own window.
    fn away(&self, now: &Now, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let calling = self.calling.read(cx);
        let (what, who) = calling.looking().stage().filter(|_| calling.is_in_window())?;
        let (is_ours, name) = (who == now.me, self.name_of(who, cx));
        Some(streams::away((what, &name, is_ours), true, &self.calling, window, cx))
    }

    fn note(words: SharedString, cx: &App) -> Div {
        div().text_color(colour(cx.colours().fg_muted)).child(text(words))
    }

    fn trouble(words: SharedString, cx: &App) -> Stateful<Div> {
        div()
            .id("voice-trouble")
            .named("voice-trouble")
            .role(Role::Alert)
            .aria_label(words.clone())
            .px(px(16.))
            .text_center()
            .text_color(colour(cx.colours().warning))
            .child(text(words))
    }

    fn buttons(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let shades = Shades {
            front: colour(colours.on_accent),
            behind: Some(colour(colours.danger)),
            front_under: colour(colours.on_accent),
            behind_under: colour(colours.danger_hover),
        };
        let calls = self.calling.read(cx).calls().clone();
        let press = move |_: &ClickEvent, _: &mut Window, _: &mut App| drop(calls.leave_channel());
        let sign = ("voice-leave", icon::PHONE_SLASH);
        let label = cx.t("guilds.voice.disconnect");
        let leave = button(sign, label, Size::Round, shades, press, window, cx);
        div()
            .flex()
            .gap(px(12.))
            .children(toggles(Size::Round, window, cx))
            .children(self.hold_to_talk.read(cx).is_shown(cx).then(|| self.hold_to_talk.clone()))
            .children(camera(&self.calling, Size::Round, window, cx))
            .children(screen(&self.calling, Size::Round, window, cx))
            .children(self.soundboard.read(cx).is_shown(cx).then(|| self.soundboard.clone()))
            .children(self.watch_together_button(window, cx))
            .child(leave)
    }

    /// The way in, or what can be done inside.
    fn footer(&self, seen: &Seen, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let note = |words, cx: &App| Self::note(cx.t(words), cx).into_any_element();
        if seen.is_here {
            return match self.calling.read(cx).stage() {
                Some(Stage::Joining) => note("guilds.voice.connecting", cx),
                _ => self.buttons(window, cx).into_any_element(),
            };
        }
        let (channel, may) = (&seen.channel, seen.channel.my_permissions);
        if !Sessions::of(cx).read(cx).config().has_calls {
            return note("guilds.voice.notSetUp", cx);
        }
        if !may.has(Permissions::CONNECT) {
            return note("guilds.voice.noPermission", cx);
        }
        let most = channel.user_limit.unwrap_or(0);
        let is_full = most > 0
            && channel.voice.len() as u64 >= most
            && !may.has(Permissions::MANAGE_CHANNELS);
        let calling = self.calling.read(cx);
        let failed = (self.has_tried && calling.stage().is_none())
            .then(|| calling.calls().read_notice(|notice| notice.text(cx.language()).into()))
            .flatten();
        let trouble = failed.or_else(|| is_full.then(|| cx.t("guilds.voice.full")));
        let press = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.has_tried = true;
            this.calling.read(cx).calls().join_channel(this.guild, this.channel);
        });
        let label = (cx.t("guilds.voice.join"), None);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .children(trouble.map(|words| Self::trouble(words, cx)))
            .child(join("join-voice", label, false, press, window, cx))
            .into_any_element()
    }

    fn nobody(cx: &App) -> Div {
        let muted = colour(cx.colours().fg_muted);
        div().size_full().flex().items_center().justify_center().child(
            div()
                .named("voice-empty")
                .p(px(16.))
                .flex()
                .flex_col()
                .items_center()
                .text_color(muted)
                .child(sign(icon::VOLUME_HIGH, 32.).text_color(muted))
                // As far as a paragraph's from what's under it.
                .child(div().mb(px(16.)).child(text(cx.t("guilds.voice.empty")))),
        )
    }
}

impl Focusable for ChannelPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ChannelPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(seen) = self.seen(cx) else { return div().into_any_element() };
        let stage = self.people.stage.clone();
        let shows_party = self.shows_party(cx);
        if let Some(watch) = &self.watch_party
            && watch.read(cx).is_place(cx.entity_id()) != shows_party
        {
            // What's told while it's drawn isn't heard.
            let (watch, page) = (watch.clone(), cx.weak_entity());
            cx.defer(move |cx| {
                if let Some(page) = page.upgrade() {
                    watch.update(cx, |it, cx| it.has_place(page.entity_id(), shows_party, cx));
                }
            });
        }
        let party = shows_party
            .then(|| div().flex_1().min_h_0().child(fitted(cx.entity(), Self::watch_together)));
        let banner = self.party(cx).filter(|_| !seen.is_here);
        let banner = banner.map(|party| watch_party::banner(&party, cx));
        let place = |it: Div| div().px(px(12.)).pt(px(12.)).child(it);
        let large = stage.as_ref().map(|stage| {
            let is_full = stage.read(cx).is_full();
            let stage = div().size_full().when(!is_full, |it| it.child(stage.clone()));
            place(stage).flex_1().min_h_0()
        });
        let away = seen.now.as_ref().and_then(|now| self.away(now, window, cx));
        let tiles = if seen.channel.voice.is_empty() {
            Self::nobody(cx).into_any_element()
        } else if stage.is_some() || shows_party {
            self.row(&seen, window, cx).into_any_element()
        } else {
            fitted(cx.entity(), Self::everybody).into_any_element()
        };
        let tiles = div().map(|it| match stage.is_some() || shows_party {
            true => it.flex_none().child(tiles),
            false => it.flex_1().min_h_0().child(tiles),
        });
        let is_there = seen.is_here && seen.now.is_some();
        let troubles = if is_there { troubles(&self.calling, cx) } else { Vec::new() };
        // They're there, but hear nobody.
        let is_deaf = seen.is_here && !seen.channel.my_permissions.has(Permissions::LISTEN);
        let deaf = is_deaf.then(|| Self::note(cx.t("guilds.voice.cantHear"), cx));
        let footer = self.footer(&seen, window, cx);
        let rest = self.calling.read(cx).rest.clone();
        div()
            .id("voice-page")
            .named("voice-page")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .children(party)
            .children(banner)
            .children(large)
            .children(away.map(|away| place(away).flex_none()))
            .child(tiles)
            .children(troubles)
            .children(deaf.map(|deaf| deaf.named("voice-deaf")))
            .child(
                div()
                    .id("voice-footer")
                    .track_focus(&rest)
                    .flex_none()
                    .flex()
                    .justify_center()
                    .pt(px(12.))
                    .px(px(16.))
                    .pb(px(16.))
                    .child(footer),
            )
            .children(self.people.menu())
            .into_any_element()
    }
}
