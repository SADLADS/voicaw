//! The player of a voice channel's party (`WatchPartyPlayer.jsx`): YouTube's own, or ours for the guild's media server, kept
//! where the others are, with our controls. YouTube's can't be pressed, or it would leave them.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, ElementId, Entity, EventEmitter,
    FocusHandle, Focusable, FontWeight, Hsla, MouseButton, MouseDownEvent, Pixels, Render, Role,
    SharedString, Stateful, Task, Window, div, prelude::*, px,
};
use voicaw_client::pages::Route;
use voicaw_client::permissions::Permissions;
use voicaw_client::settings::Loudness;
use voicaw_client::watch_party::{
    Do, EVERY, Follower, Party, Place, Seen, clock, play, skip, tell_duration, youtube,
};

use super::panel::title;
use super::screening::Screening;
use super::{Spot, WatchParty};
use crate::assets::icon;
use crate::button::{Button, Size, own_focus, ring};
use crate::corner_slot::WIDE;
use crate::full::{self, Fills, Leave};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::own_window::OwnWindow;
use crate::pages;
use crate::session::Sessions;
use crate::slider::Slider;
use crate::ui::{colour, icon, placed, text, tip};
use crate::voice::tabular;
use crate::web_player::{Told, WebPlayer, youtube_site};

/// How high its controls are.
pub const CONTROLS: f32 = 44.;
pub const ROUND: f32 = 8.;
/// Narrower than these, there's no room for how loud it is, how long it is, and where it is.
const NO_VOLUME: f32 = 420.;
const NO_LENGTH: f32 = 340.;
const NO_TIME: f32 = 280.;

pub struct Player {
    watch: Entity<WatchParty>,
    home: Entity<Home>,
    at: Place,
    web: Option<Entity<WebPlayer>>,
    /// While what's on is the guild's own server's.
    screening: Option<Entity<Screening>>,
    /// There's no web view on this computer.
    is_unavailable: bool,
    follower: Follower,
    /// What it was last followed with: another one is acted on at once.
    party: Option<Party>,
    /// It has answered, so it hears what it's told.
    is_ready: bool,
    /// Its loudness, from 0 to 100, as it was told.
    loud: Option<u8>,
    /// The video whose length was said.
    measured: Option<i64>,
    /// Where the seek bar is being dragged to.
    dragged: Option<f32>,
    is_full: bool,
    /// Where it was drawn last.
    was: Spot,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
    _looks: Task<()>,
}

impl EventEmitter<Leave> for Player {}

impl OwnWindow for Player {
    fn title(&self, cx: &App) -> SharedString {
        let Some((party, _)) = self.now(cx) else { return cx.t("voice.watchParty.windowTitle") };
        let title = title(party.current.title.as_ref(), cx);
        cx.t_with("voice.watchParty.windowTitleOf", &[("title", &title)])
    }

    fn bring_back(_: &mut Window, cx: &mut App) {
        let watch = Home::of(cx).and_then(|home| home.read(cx).watch_party().cloned());
        if let Some(watch) = watch {
            watch.update(cx, |watch, cx| watch.set_in_window(false, cx));
        }
    }
}

impl Focusable for Player {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Fills for Player {
    fn set_full(&mut self, is_full: bool, cx: &mut Context<Self>) {
        self.is_full = is_full;
        cx.notify();
    }
}

impl Player {
    pub(super) fn new(
        watch: Entity<WatchParty>,
        home: Entity<Home>,
        at: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&watch, window, |this, _, window, cx| this.changed(window, cx)).detach();
        let looks = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                if this.update(cx, |this, cx| this.look(cx)).is_err() {
                    return;
                }
            }
        });
        let mut this = Self {
            watch,
            home,
            at,
            web: None,
            screening: None,
            is_unavailable: false,
            follower: Follower::default(),
            party: None,
            is_ready: false,
            loud: None,
            measured: None,
            dragged: None,
            is_full: false,
            was: Spot::Page,
            bounds: Rc::default(),
            focus: cx.focus_handle(),
            _looks: looks,
        };
        this.changed(window, cx);
        this
    }

    pub fn place(&self) -> Place {
        self.at
    }

    pub fn is_full(&self) -> bool {
        self.is_full
    }

    fn now(&self, cx: &App) -> Option<(Party, f64)> {
        let watch = self.watch.read(cx);
        let party = watch.party(self.at.1)?;
        Some((party.clone(), watch.position(party)))
    }

    /// YouTube may see who watches: by itself, or here since it was pressed.
    fn is_allowed(&self, cx: &App) -> bool {
        cx.settings().privacy.youtube || self.watch.read(cx).allowed.contains(&self.at.1)
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spot = self.spot(cx);
        if std::mem::replace(&mut self.was, spot) == Spot::Window && spot != Spot::Window {
            // That window may have been as large as the screen.
            self.is_full = false;
        }
        let party = self.now(cx).map(|(party, _)| party);
        if party != self.party {
            self.party = party;
            self.follower.hurry();
            self.look(cx);
        }
        self.start(window, cx);
        cx.notify();
    }

    /// Opens the player for what's on. YouTube's begins with it by itself.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((party, position)) = self.now(cx) else { return };
        if party.current.is_media() {
            self.web = None;
            if self.screening.is_none() {
                let loud = Self::loudness(cx);
                let screening = cx.new(|_| Screening::new(self.at, loud));
                cx.observe(&screening, |_, _, cx| cx.notify()).detach();
                self.screening = Some(screening);
                // It's told what to load.
                self.follower = Follower::default();
                self.look(cx);
            }
            return;
        }
        self.screening = None;
        let Some(video) = party.current.video_id.as_deref() else { return };
        if self.web.is_some() || self.is_unavailable || !self.is_allowed(cx) {
            return;
        }
        let address = youtube::address(&youtube_site(), video, position, party.playing);
        let label = cx.t("voice.watchParty.playerTitle");
        let web = cx.new(|cx| WebPlayer::new(address, label, window, cx).steered(px(ROUND)));
        cx.subscribe(&web, |this, web, told, cx| {
            // Not of one that's been replaced.
            if this.web.as_ref() != Some(&web) {
                return;
            }
            match told {
                Told::Answer(answer) => {
                    if let Some(seen) = youtube::seen(answer) {
                        this.follow(seen, cx);
                    }
                }
                // Nothing in it can be pressed.
                Told::Link(_) => {}
                Told::Unavailable => {
                    this.is_unavailable = true;
                    this.web = None;
                }
                Told::Over => this.web = None,
            }
            cx.notify();
        })
        .detach();
        self.follower = Follower::of(party.current.id);
        (self.is_ready, self.loud) = (false, None);
        self.web = Some(web);
    }

    /// Asks the player where it is.
    fn look(&mut self, cx: &mut Context<Self>) {
        if let Some(web) = &self.web {
            web.update(cx, WebPlayer::begin);
            web.read(cx).ask_page(youtube::LOOK);
        }
        if let Some(screening) = &self.screening {
            let seen = screening.read(cx).seen(cx);
            self.follow(seen, cx);
        }
        // The time goes on.
        if self.party.as_ref().is_some_and(|party| party.playing) {
            cx.notify();
        }
    }

    fn follow(&mut self, seen: Seen, cx: &mut Context<Self>) {
        let Some((party, position)) = self.now(cx) else { return };
        // The other player's, which is about to go.
        if party.current.is_media() != self.screening.is_some() {
            return;
        }
        self.is_ready = true;
        self.tell_loudness(cx);
        let item = &party.current;
        for what in self.follower.follow(&party, position, seen, Instant::now()) {
            self.tell(what, &party, cx);
        }
        let is_new = item.duration.is_none() && self.measured != Some(item.id);
        // Of the video before, it may still be this one's.
        if is_new && seen.duration > 0. && self.follower.has_loaded(item.id) {
            self.measured = Some(item.id);
            let (at, item) = (self.at, item.id);
            let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
            // If it isn't heard, somebody else's may be.
            cx.spawn(async move |_, _| {
                let _ = tell_duration(&server, at, item, seen.duration).await;
            })
            .detach();
        }
    }

    fn tell(&self, what: Do, party: &Party, cx: &mut App) {
        if let Some(screening) = &self.screening {
            screening.update(cx, |screening, cx| screening.tell(what, party.current.id, cx));
        }
        if let (Some(web), Some(video)) = (&self.web, &party.current.video_id) {
            web.read(cx).run(youtube::told(what, video));
        }
    }

    /// From 0 to 1.
    fn loudness(cx: &App) -> f32 {
        let settings = cx.settings();
        if settings.muting.is_deafened() { 0. } else { settings.party_loudness.heard() }
    }

    fn tell_loudness(&mut self, cx: &mut App) {
        let heard = Self::loudness(cx);
        if let Some(screening) = &self.screening {
            screening.update(cx, |screening, cx| screening.set_loudness(heard, cx));
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "from 0 to 100"
        )]
        let loud = (heard * 100.).round() as u8;
        if self.is_ready
            && self.loud != Some(loud)
            && let Some(web) = &self.web
        {
            self.loud = Some(loud);
            web.read(cx).run(youtube::loud(loud));
        }
    }

    fn set_loudness(&mut self, to: Loudness, cx: &mut Context<Self>) {
        cx.change_settings(|settings| settings.party_loudness = to);
        self.tell_loudness(cx);
        cx.notify();
    }

    /// For everybody.
    fn play(&self, playing: Option<bool>, position: Option<f64>, cx: &mut Context<Self>) {
        let (Some(party), at) = (&self.party, self.at) else { return };
        let item = party.current.id;
        self.watch.update(cx, |watch, cx| {
            watch
                .change(at, cx, async move |server| {
                    play(&server, at, item, playing, position).await
                })
                .detach();
        });
    }

    fn seek(&mut self, cx: &mut Context<Self>) {
        if let Some(to) = self.dragged.take() {
            self.play(None, Some(to.into()), cx);
            cx.notify();
        }
    }

    fn spot(&self, cx: &App) -> Spot {
        self.watch.read(cx).spot()
    }

    fn toggle_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.spot(cx) == Spot::Window {
            return window.toggle_fullscreen();
        }
        window.focus(&self.focus, cx);
        full::toggle(cx.entity(), self.is_full, window, cx);
    }

    /// What has to be pressed before anything plays.
    fn asks(words: Option<SharedString>, button: Button) -> Div {
        div()
            .absolute()
            .inset_0()
            .p(px(16.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .text_center()
            .text_color(gpui::white())
            .children(words.map(|words| div().max_w(px(360.)).child(text(words))))
            .child(button)
    }

    fn stage(&self, party: &Party, cx: &mut Context<Self>) -> Stateful<Div> {
        let trouble = self.screening.as_ref().and_then(|it| it.read(cx).trouble().cloned());
        let over = if let Some(trouble) = trouble {
            let press = cx.listener(|this, _: &ClickEvent, _, cx| {
                if let Some((party, from)) = this.now(cx) {
                    this.follower = Follower::of(party.current.id);
                    this.tell(Do::Load { from, plays: party.playing }, &party, cx);
                }
            });
            let button = Button::new("party-again", cx.t("voice.watchParty.media.tryAgain"));
            let button = button.called("party-again").on_press(press);
            Some(Self::asks(Some(trouble), button))
        } else if self.screening.is_some() {
            None
        } else if self.is_unavailable {
            let address = party.current.video_id.as_deref().unwrap_or_default();
            let address = format!("https://www.youtube.com/watch?v={address}");
            let button = Button::new("on-youtube", cx.t("media.youtube.openOnYouTube"))
                .on_press(move |_, _, cx| cx.open_url(&address));
            Some(Self::asks(Some(cx.t("native.noWebPlayer")), button))
        } else if !self.is_allowed(cx) {
            let press = cx.listener(|this, _: &ClickEvent, window, cx| {
                let channel = this.at.1;
                this.watch.update(cx, |watch, _| watch.allowed.insert(channel));
                this.start(window, cx);
                cx.notify();
            });
            let button = Button::new("watch-here", cx.t("voice.watchParty.loadPlayer"));
            let button = button.called("watch-here").on_press(press);
            Some(Self::asks(Some(cx.t("voice.watchParty.consent")), button))
        } else if self.web.is_none() || self.follower.is_blocked() {
            let press = cx.listener(|this, _: &ClickEvent, window, cx| {
                this.start(window, cx);
                if let Some((party, position)) = this.now(cx) {
                    for what in this.follower.retry(position) {
                        this.tell(what, &party, cx);
                    }
                }
                cx.notify();
            });
            let button = Button::new("start-party", cx.t("voice.watchParty.clickToWatch"));
            let button = button.called("start-party");
            Some(Self::asks(None, button.icon(icon::PLAY).size(Size::Normal).on_press(press)))
        } else {
            None
        };
        div()
            .id("party-stage")
            .named("party-stage")
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if event.click_count == 2 {
                        this.toggle_full(window, cx);
                    }
                }),
            )
            .children(self.web.clone())
            .children(self.screening.clone())
            .children(over)
    }

    fn controls(
        &self,
        party: &Party,
        position: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let is_small = self.is_small(cx);
        let front = if is_small { colour(cx.colours().fg) } else { gpui::white() };
        let wide = f32::from(self.bounds.get().size.width);
        let (may_control, is_mine) = {
            let home = self.home.read(cx);
            let guilds = home.guilds();
            let channel = guilds.layout(self.at.0).and_then(|layout| layout.channel(self.at.1));
            let may = channel
                .is_some_and(|channel| channel.my_permissions.has(Permissions::CONTROL_PLAYBACK));
            (may, party.current.added_by == Some(home.directory().me()))
        };
        let playing = party.playing;
        let words = if playing { "voice.watchParty.pause" } else { "voice.watchParty.play" };
        let sign = if playing { icon::PAUSE } else { icon::PLAY };
        let toggle = may_control.then(|| {
            tool(("party-play", sign, front), cx.t(words), None, window, cx).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.play(Some(!playing), None, cx)),
            )
        });
        let (at, item) = (self.at, party.current.id);
        let next = (may_control || is_mine).then(|| {
            let words = cx.t("voice.watchParty.skip");
            tool(("party-skip", icon::FORWARD_STEP, front), words, None, window, cx).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.watch.update(cx, |watch, cx| {
                        watch
                            .change(at, cx, async move |server| skip(&server, at, item).await)
                            .detach();
                    });
                }),
            )
        });

        #[expect(clippy::cast_possible_truncation, reason = "seconds")]
        let (length, position) =
            (party.current.duration.unwrap_or(0.) as f32, self.dragged.unwrap_or(position as f32));
        let length_words = (length > 0. && (is_small || wide > NO_LENGTH))
            .then(|| div().child(text(format!("\u{a0}/ {}", clock(length.into())))));
        let time = (is_small || wide > NO_TIME).then(|| {
            div()
                .named("party-time")
                .flex_none()
                .flex()
                .px(px(4.))
                .text_size(px(12.8))
                .font_features(tabular())
                .child(text(clock(position.into())))
                .children(length_words)
        });
        let along = if length > 0. && !is_small {
            let (this, let_go) = (cx.weak_entity(), cx.weak_entity());
            let label = cx.t("voice.watchParty.seek");
            let range = 0. ..=length.floor();
            let slider =
                Slider::new("party-along", label, range, 1., position, move |to, _, cx| {
                    // Gone with its player.
                    let _ = this.update(cx, |this, cx| {
                        this.dragged = Some(to.round());
                        cx.notify();
                    });
                });
            let slider = slider.disabled(!may_control).on_let_go(move |_, cx| {
                let _ = let_go.update(cx, Self::seek);
            });
            slider.into_any_element()
        } else {
            div().flex_1().into_any_element()
        };
        let paused = (!playing && (is_small || wide > NO_VOLUME)).then(|| {
            div()
                .flex_none()
                .text_size(px(12.))
                .font_weight(FontWeight::BOLD)
                .opacity(0.8)
                .child(text(cx.t("voice.watchParty.paused").to_uppercase()))
        });

        let settings = cx.settings();
        let (loudness, is_deaf) = (settings.party_loudness, settings.muting.is_deafened());
        let is_silent = is_deaf || loudness.heard() == 0.;
        let sign = if is_silent { icon::VOLUME_XMARK } else { icon::VOLUME_HIGH };
        let words = if is_silent { "voice.watchParty.unmute" } else { "voice.watchParty.mute" };
        let hint = is_deaf.then(|| cx.t("voice.watchParty.deafened"));
        let mute = tool(("party-mute", sign, front), cx.t(words), hint, window, cx);
        let mute = match is_deaf {
            true => mute.opacity(0.5),
            false => mute.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                // As loud as it gets, as today.
                let to = if loudness.heard() == 0. { 1. } else { 0. };
                this.set_loudness(Loudness::of(to), cx);
            })),
        };
        let volume = (!is_small && wide > NO_VOLUME).then(|| {
            let this = cx.weak_entity();
            let label = cx.t("voice.watchParty.volume");
            let now = loudness.heard() * 100.;
            let slider =
                Slider::new("party-volume", label, 0. ..=100., 1., now, move |to, _, cx| {
                    let to = Loudness::of(to.round() / 100.);
                    let _ = this.update(cx, |this, cx| this.set_loudness(to, cx));
                });
            div().flex_none().w(px(80.)).flex().child(slider)
        });
        let (sign, words) = match self.is_full {
            true => (icon::COMPRESS, "voice.watchParty.exitFullscreen"),
            false => (icon::EXPAND, "voice.watchParty.fullscreen"),
        };
        let full = (!is_small).then(|| {
            tool(("party-full", sign, front), cx.t(words), None, window, cx).on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_full(window, cx)),
            )
        });
        let out = (!is_small).then(|| self.out(front, window, cx));
        div()
            .flex_none()
            .h(px(CONTROLS))
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(4.))
            .children(toggle)
            .children(next)
            .children(time)
            .child(along)
            .children(paused)
            .child(mute)
            .children(volume)
            .children(out)
            .children(full)
    }

    /// In the corner, with less to press.
    fn is_small(&self, cx: &App) -> bool {
        !self.is_full && self.spot(cx) == Spot::Corner
    }

    /// Into a window of its own, or out of it.
    fn out(&self, front: Hsla, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_out = self.spot(cx) == Spot::Window;
        let (id, sign, words) = match is_out {
            true => {
                ("party-back", icon::DOWN_LEFT_AND_UP_RIGHT_TO_CENTER, "voice.watchParty.bringBack")
            }
            false => ("party-out", icon::UP_RIGHT_FROM_SQUARE, "voice.watchParty.popOut"),
        };
        let press = cx.listener(move |this, _: &ClickEvent, _, cx| {
            if this.is_full && !is_out {
                cx.emit(Leave);
            }
            this.watch.update(cx, |watch, cx| watch.set_in_window(!is_out, cx));
        });
        tool((id, sign, front), cx.t(words), None, window, cx).on_click(press)
    }

    /// Over it in the corner.
    fn bar(&self, party: &Party, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let front = colour(cx.colours().fg);
        let title = title(party.current.title.as_ref(), cx);
        let (guild, channel) = self.at;
        let words = cx.t("voice.watchParty.openChannel");
        let there = tool(("party-open", icon::ARROW_RIGHT, front), words, None, window, cx)
            .on_click(move |_, _, cx| pages::go(Route::guild(guild, Some(channel)), cx));
        let words = cx.t("voice.watchParty.closePlayer");
        // Not while the player's being changed: that's the end of it.
        let watch = self.watch.clone();
        let close = tool(("party-close", icon::XMARK, front), words, None, window, cx)
            .on_click(move |_, _, cx| watch.update(cx, WatchParty::dismiss));
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .py(px(2.))
            .pl(px(10.))
            .pr(px(4.))
            .child(
                div()
                    .id("party-title")
                    .named("party-title")
                    .tooltip(tip(title.clone()))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.6))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(title)),
            )
            .child(there)
            .child(self.out(front, window, cx))
            .child(close)
    }

    fn whole(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (party, position) = self.now(cx)?;
        let is_small = self.is_small(cx);
        let is_edged = self.is_full || self.spot(cx) == Spot::Window;
        let round = if is_edged { 0. } else { ROUND };
        // Its upper corners are those of the video, unless its title is over it.
        let above = px(if is_small { 0. } else { round });
        if let Some(web) = &self.web {
            web.read(cx).set_round(above);
        }
        if let Some(screening) = &self.screening {
            screening.update(cx, |screening, cx| screening.set_round(above, cx));
        }
        let colours = cx.colours();
        let (behind, front) = match is_small {
            true => (colour(colours.popup), colour(colours.fg)),
            false => (gpui::black(), gpui::white()),
        };
        let bar = is_small.then(|| self.bar(&party, window, cx));
        let stage = self.stage(&party, cx);
        let stage = match is_small {
            true => stage.flex_none().h(px(WIDE * 9. / 16.)).bg(gpui::black()),
            false => stage.flex_1().min_h_0(),
        };
        let whole = div()
            .id("party-player")
            .named("party-player")
            .role(Role::Group)
            .aria_label(cx.t("voice.watchParty.playerTitle"))
            .track_focus(&self.focus)
            .map(|it| if is_small { it.w_full() } else { it.size_full() })
            .flex()
            .flex_col()
            .rounded(px(round))
            .bg(behind)
            .text_color(front)
            .child(placed(&self.bounds))
            .children(bar)
            .child(stage)
            .child(self.controls(&party, position, window, cx));
        Some(whole.into_any_element())
    }
}

impl Render for Player {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Whatever was changed elsewhere.
        self.tell_loudness(cx);
        let is_small = self.is_small(cx);
        let whole = self.whole(window, cx);
        div().map(|it| if is_small { it.w_full() } else { it.size_full() }).children(whole)
    }
}

/// `hint`: what it says under the pointer, if that's something else.
pub(super) fn tool(
    (id, path, front): (&'static str, &'static str, Hsla),
    label: SharedString,
    hint: Option<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    const SIGN: f32 = 16.;
    let focus = own_focus(ElementId::from(id), window, cx).tab_stop(true);
    let under = colour(cx.colours().bg_hover);
    let sign = icon(path).h(px(SIGN)).w(px(SIGN * icon::wide(path)));
    div()
        .id(id)
        .named(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .tooltip(tip(hint.unwrap_or(label)))
        .track_focus(&focus)
        .relative()
        .flex_none()
        .size(px(32.))
        // In the corner it isn't dragged by it.
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .hover(move |it| it.bg(under))
        .cursor_pointer()
        .child(sign.text_color(front))
        .children(ring(&focus, 6., 0., window, cx))
}
