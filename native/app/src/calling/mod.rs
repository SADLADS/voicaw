//! Calls, for as long as somebody's logged in: `Calls` says which to be in, and this is in it. Around that it holds the
//! key that's held to talk, keeps the screen on, and plays the sounds of it all.

pub mod bar;
mod camera;
pub mod channel_page;
pub(crate) mod controls;
pub mod elsewhere;
pub mod face;
mod games;
pub mod in_voice;
pub mod looking;
mod microphone;
mod mix;
pub mod panel;
mod people;
#[cfg(feature = "drive")]
mod pretend;
pub mod ringing;
pub mod room;
pub mod screen;
mod screen_picker;
mod sending;
mod show;
pub mod sight;
mod stage;
pub mod stage_bar;
pub mod streams;
pub(crate) mod volume;
pub mod ways;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use futures::future::join_all;
use gpui::{
    App, AppContext, ClickEvent, Context, Div, Entity, EntityId, FocusHandle, SharedString,
    Stateful, Task, Window,
};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use voicaw_call::What;
use voicaw_client::calls::{self, Calls, InChannel, Order, Somebody, With};
use voicaw_client::pages::Route;
use voicaw_client::settings::Settings;
use voicaw_client::sounds::Sound;
use voicaw_client::streaming::Limit;
use voicaw_client::voice::Sent;
use voicaw_desktop::Place;
use voicaw_desktop::awake::Awake;
use voicaw_desktop::keyboard::{self, Keyboard};
use voicaw_desktop::keys::Hold;
use voicaw_sound::Whose;

use self::looking::Looking;
use self::room::{Now, Stage, Trouble, Unshared, Wished, Wishes};
use self::screen::Shared;
use self::ways::Source;
use crate::assets::icon;
use crate::header_button::{Is, Under, header_button};
use crate::home::Home;
use crate::look::Looks;
use crate::session::Sessions;
use crate::shell;
use crate::sounds;
use crate::ui::colour;
use crate::video::Heard;

/// How long a camera that isn't shown any more still comes.
const MOVES: Duration = Duration::from_millis(300);

/// To be observed.
pub struct Calling {
    calls: Calls,
    wishes: watch::Sender<Wishes>,
    now: watch::Receiver<Option<Now>>,
    /// Made when there's first a key to listen for.
    keyboard: Option<Keyboard>,
    held: Option<Hold>,
    awake: Option<Awake>,
    /// How it was when it was last looked at.
    before: Option<Now>,
    /// We were in something, and are on the way to something else, or back.
    goes_on: bool,
    looking: Looking,
    /// Where cameras are shown, by whose and what shows them, and how large in pixels.
    cameras: HashMap<(String, EntityId), (u32, u32)>,
    /// What's large has a window of its own.
    is_in_window: bool,
    /// The panels over the chat it's in.
    pages: HashSet<EntityId>,
    /// The call's panel: it keeps the keyboard for a large camera whose button is gone once it's pressed.
    rest: FocusHandle,
    /// In which session the others were last told whose screen we watch, and whose.
    told: (String, Option<String>),
    /// How often our camera was turned on or off, or our screen shared.
    presses: usize,
    /// The last of them of which it was read why the camera failed, and why the screen did.
    read: usize,
    read_screen: usize,
    _follows: Vec<Task<()>>,
}

/// Where calls run: their sound mustn't wait for anything else. Its threads begin with the first call.
fn runtime() -> &'static Runtime {
    static CALLS: LazyLock<Runtime> = LazyLock::new(|| {
        Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("calls")
            .enable_all()
            .build()
            .expect("the system starts a thread")
    });
    &CALLS
}

impl Calling {
    pub fn new(calls: Calls, mut orders: UnboundedReceiver<Order>, cx: &mut App) -> Entity<Self> {
        let ways = Arc::new(cx.default_global::<Heard>().clone());
        let settings = cx.settings();
        let mut wishes = Wishes::default();
        follow(&mut wishes, settings);
        calls.set_muting(settings.muting);
        let (wishes, wished) = watch::channel(wishes);
        let (say, mut now) = watch::channel(None);
        let (tell, mut told) = unbounded_channel();
        cx.background_spawn(async move {
            let Some(first) = orders.recv().await else { return };
            // It ends by itself, once this and `Calls` are gone.
            runtime().spawn(room::run((first, orders), ways, wished, say, tell));
        })
        .detach();
        let current = now.clone();
        let mut changes = calls.changes();
        cx.new(|cx| {
            cx.on_app_quit(|this: &mut Self, _| {
                let done = join_all(this.calls.leave());
                async move { drop(done.await) }
            })
            .detach();
            let follows = vec![
                cx.spawn(async move |this, cx| {
                    while changes.changed().await.is_ok() {
                        if this.update(cx, Self::rings).is_err() {
                            return;
                        }
                    }
                }),
                cx.spawn(async move |this, cx| {
                    while now.changed().await.is_ok() {
                        if this.update(cx, Self::changed).is_err() {
                            return;
                        }
                    }
                }),
                cx.spawn(async move |this, cx| {
                    while let Some((call, told)) = told.recv().await {
                        if this.update(cx, |this, _| this.calls.tell(&call, told)).is_err() {
                            return;
                        }
                    }
                }),
            ];
            Self {
                calls,
                wishes,
                now: current,
                keyboard: None,
                held: None,
                awake: None,
                before: None,
                goes_on: false,
                looking: Looking::default(),
                cameras: HashMap::new(),
                is_in_window: false,
                pages: HashSet::new(),
                rest: cx.focus_handle(),
                told: Default::default(),
                presses: 0,
                read: 0,
                read_screen: 0,
                _follows: follows,
            }
        })
    }

    pub fn calls(&self) -> &Calls {
        &self.calls
    }

    /// The call this device is in, as far as its sound goes.
    pub fn now(&self) -> Option<Now> {
        self.now.borrow().clone()
    }

    /// The voice channel we're in, or about to be.
    pub fn channel(&self) -> Option<InChannel> {
        self.calls.channel()
    }

    /// How we're connected to a call or a voice channel, for as long as we mean to be in it.
    pub fn stage(&self) -> Option<Stage> {
        let now = self.now.borrow();
        let now = now.as_ref().filter(|now| self.calls.is_in_room(&now.call));
        match self.channel() {
            Some(channel) if channel.is_lost => Some(Stage::Reconnecting),
            Some(_) => Some(now.map_or(Stage::Joining, |now| now.stage)),
            None => now.map(|now| now.stage),
        }
    }

    /// Where what we're in is shown.
    pub fn route(&self) -> Option<Route> {
        match self.channel() {
            Some(channel) => Some(Route::guild(channel.guild, Some(channel.channel))),
            None => self.calls.now().map(|call| route_of(&call.with)),
        }
    }

    pub fn looking(&self) -> &Looking {
        &self.looking
    }

    /// Somebody's screen is to be seen and heard, or none any more.
    pub fn watch(&mut self, who: Option<&str>, cx: &mut Context<Self>) {
        self.looks(|looking| looking.watch(who), cx);
    }

    /// Our own camera, on or off.
    pub fn toggle_camera(&mut self) {
        let Some(now) = self.now() else { return };
        self.presses += 1;
        let wished = Wished { call: now.call, press: self.presses };
        self.wishes.send_modify(|wishes| wishes.camera = (!now.has_camera).then_some(wished));
    }

    /// It can be turned on, or off.
    pub fn has_camera_button(&self) -> bool {
        let now = self.now.borrow();
        now.as_ref().is_some_and(|now| {
            now.has_camera || (now.stage == Stage::Connected && now.allowed.camera)
        })
    }

    /// Why it couldn't be turned on, until that's been read.
    pub fn camera_trouble(&self) -> Option<Trouble> {
        let now = self.now.borrow();
        let (press, why) = now.as_ref()?.camera_trouble?;
        (press > self.read).then_some(why)
    }

    pub fn dismiss_camera_trouble(&mut self, cx: &mut Context<Self>) {
        self.read = self.presses;
        cx.notify();
    }

    /// It can be shared, or not be any more.
    pub fn has_screen_button(&self) -> bool {
        self.is_sharing() || self.screen_limit().is_some()
    }

    pub fn is_sharing(&self) -> bool {
        self.now.borrow().as_ref().is_some_and(|now| now.has_screen)
    }

    /// The most of our screen that may be sent. None while it can't be shared.
    pub fn screen_limit(&self) -> Option<Limit> {
        let now = self.now.borrow();
        let now = now.as_ref()?;
        (now.stage == Stage::Connected && now.allowed.screen).then_some(now.limit)
    }

    /// As it's chosen in the settings.
    pub fn share_screen(&mut self, source: Source, sound: Option<Whose>, cx: &mut Context<Self>) {
        let Some(now) = self.now() else { return };
        self.presses += 1;
        let wished = Wished { call: now.call, press: self.presses };
        let quality = cx.settings().stream_quality;
        let shared = Shared { wished, source, quality, sound };
        self.wishes.send_modify(|wishes| wishes.screen = Some(shared));
    }

    pub fn stop_sharing(&mut self) {
        self.wishes.send_modify(|wishes| wishes.screen = None);
    }

    /// That our screen or its sound couldn't be shared, until that's been read.
    pub fn screen_trouble(&self) -> Option<Unshared> {
        let now = self.now.borrow();
        let (press, why) = now.as_ref()?.screen_trouble?;
        (press > self.read_screen).then_some(why)
    }

    pub fn dismiss_screen_trouble(&mut self, cx: &mut Context<Self>) {
        self.read_screen = self.presses;
        cx.notify();
    }

    /// Somebody's camera is to be large, or everybody's as before.
    pub fn focus(&mut self, who: Option<&str>, cx: &mut Context<Self>) {
        self.looks(|looking| looking.focus(who), cx);
    }

    pub fn is_in_window(&self) -> bool {
        self.is_in_window
    }

    /// What's large goes into a window of its own, or back to where it was.
    pub fn set_in_window(&mut self, is_in_window: bool, cx: &mut Context<Self>) {
        let is_in_window = is_in_window && self.looking.stage().is_some();
        if std::mem::replace(&mut self.is_in_window, is_in_window) != is_in_window {
            cx.notify();
        }
    }

    /// Escape and the arrows are still for the camera that's large, not for the message box.
    fn keep_keyboard(&self, window: &mut Window, cx: &mut App) {
        if self.looking.focused().is_some() {
            window.focus(&self.rest, cx);
        }
    }

    /// What's large is our own.
    fn is_ours_large(&self) -> bool {
        let now = self.now.borrow();
        self.looking.stage().is_some_and(|(_, who)| now.as_ref().is_some_and(|now| now.me == who))
    }

    /// The chat that the call's in is open.
    pub fn is_on_page(&self) -> bool {
        !self.pages.is_empty()
    }

    /// `panel` is over that chat, or not any more.
    fn on_page(&mut self, panel: EntityId, is_there: bool, cx: &mut Context<Self>) {
        let is_new = if is_there { self.pages.insert(panel) } else { self.pages.remove(&panel) };
        if is_new {
            cx.notify();
        }
    }

    /// It's shown there from now on, or as large as this.
    fn camera_shown(&mut self, who: &str, by: EntityId, size: (u32, u32)) {
        if self.cameras.insert((who.to_owned(), by), size) != Some(size) {
            self.wish_for_cameras();
        }
    }

    /// Whatever showed it is gone. It's only let go a moment later, as something else may show it right after.
    fn camera_gone(&mut self, by: EntityId, cx: &mut Context<Self>) {
        self.cameras.retain(|(_, shows), _| *shows != by);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(MOVES).await;
            // Unless they've logged out.
            let _ = this.update(cx, |this, _| this.wish_for_cameras());
        })
        .detach();
    }

    /// Each as large as the largest place it's shown in.
    fn wish_for_cameras(&self) {
        let mut cameras = BTreeMap::<String, (u32, u32)>::new();
        let now = self.now.borrow();
        for ((who, _), size) in &self.cameras {
            // Our own doesn't come from anywhere.
            if now.as_ref().is_some_and(|now| now.me == *who) {
                continue;
            }
            let most = cameras.entry(who.clone()).or_default();
            *most = (most.0.max(size.0), most.1.max(size.1));
        }
        drop(now);
        self.wishes.send_if_modified(|wishes| {
            let is_new = wishes.cameras != cameras;
            wishes.cameras = cameras;
            is_new
        });
    }

    fn looks(&mut self, change: impl FnOnce(&mut Looking), cx: &mut Context<Self>) {
        let before = self.looking.clone();
        change(&mut self.looking);
        self.looking.follow(self.now.borrow().as_ref());
        self.wishes.send_if_modified(|wishes| {
            let watching = self.watching_others();
            let is_new = wishes.watching != watching;
            wishes.watching = watching;
            is_new
        });
        self.tell_who_is_watched();
        // Its window goes with it.
        self.is_in_window &= self.looking.stage().is_some();
        if self.looking != before {
            cx.notify();
        }
    }

    /// Our own screen doesn't come from anywhere, and nobody's told that we see it.
    fn watching_others(&self) -> Option<String> {
        let now = self.now.borrow();
        let is_ours = |who: &str| now.as_ref().is_some_and(|now| now.me == who);
        self.looking.watching().filter(|who| !is_ours(who)).map(str::to_owned)
    }

    /// Once for each change. In a new session nobody's thought to be watched.
    fn tell_who_is_watched(&mut self) {
        let watching = self.watching_others();
        let now = self.now.borrow();
        let Some(now) = now.as_ref().filter(|now| now.stage == Stage::Connected) else { return };
        if self.told.0 != now.session {
            self.told = (now.session.clone(), None);
        }
        if self.told.1 != watching {
            self.calls.watches(watching.as_deref());
            self.told.1 = watching;
        }
    }

    /// Before logging out: done once the server knows, which it only learns from whoever's logged in.
    pub fn leave(&self) -> Vec<JoinHandle<()>> {
        self.calls.leave()
    }

    /// Something's chosen, or somebody's muted.
    pub(crate) fn follow_settings(cx: &mut App) {
        // After whatever's changing them.
        cx.defer(|cx| {
            let calling = Home::of(cx).and_then(|home| home.read(cx).calling().cloned());
            let Some(calling) = calling else { return };
            calling.update(cx, |this, cx| {
                this.wishes.send_if_modified(|now| follow(now, cx.settings()));
                this.calls.set_muting(cx.settings().muting);
                this.listen();
            });
        });
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let now = self.now();
        self.stays_on();
        self.listen();
        // Our own is seen at once.
        let is_new = |now: &&Now| now.has_screen && !self.is_shared_before(now);
        let shared = now.as_ref().filter(is_new).map(|now| now.me.clone());
        self.looks(
            |looking| {
                if shared.is_some() {
                    looking.watch(shared.as_deref())
                }
            },
            cx,
        );
        if now.is_none() && !self.calls.is_somewhere() {
            self.awake = None;
        } else if self.awake.is_none() {
            self.awake = Some(shell::keep_awake(cx.t("calls.group.inTheCall")));
        }
        self.sounds(cx);
        cx.notify();
    }

    /// What's to be heard of how it is now, and of that the microphone doesn't work.
    fn sounds(&mut self, cx: &mut Context<Self>) {
        let now = self.now();
        let before = std::mem::replace(&mut self.before, now.clone());
        let failures = |now: &Option<Now>| now.as_ref().map_or(0, |now| now.failures);
        if failures(&now) > failures(&before) {
            // Being heard again is trying it again.
            cx.change_settings(|settings| settings.muting.mute());
        }
        let is_heard = !cx.settings().muting.is_silent();
        let is_in = |it: &Option<Now>| it.as_ref().is_some_and(|it| it.stage != Stage::Joining);
        self.goes_on |= is_in(&before) && !is_in(&now);
        let ends = self.goes_on && !is_in(&now) && !self.calls.is_somewhere();
        self.goes_on &= !is_in(&now) && !ends;
        let changes = sounds_of(before.as_ref(), now.as_ref());
        for sound in ends.then_some(Sound::Disconnect).into_iter().chain(changes) {
            // What's sent while the key's held is only worth a sound if it's heard.
            if is_heard || !matches!(sound, Sound::PushToTalkOn | Sound::PushToTalkOff) {
                sounds::play(sound, cx);
            }
        }
    }

    /// Our camera and screen are only on in what they were turned on in. A camera waits for a channel that's lost.
    fn stays_on(&self) {
        let now = self.now.borrow().as_ref().map(|now| now.call.clone());
        let is_there = now.is_some();
        let call = || self.calls.now().map(|call| call.id);
        let at = now.or_else(|| self.channel().map(|channel| channel.room())).or_else(call);
        self.wishes.send_if_modified(|wishes| {
            let is_new = wishes.is_in(at.as_deref());
            let had_screen = !is_there && wishes.screen.take().is_some();
            is_new || had_screen
        });
    }

    fn is_shared_before(&self, now: &Now) -> bool {
        self.before.as_ref().is_some_and(|before| before.call == now.call && before.has_screen)
    }

    /// There's another call or channel, or none, or it's been answered.
    fn rings(&mut self, cx: &mut Context<Self>) {
        self.stays_on();
        self.sounds(cx);
        if !self.calls.is_somewhere() && self.now.borrow().is_none() {
            self.awake = None;
        }
        let call = self.calls.now();
        let ringing = call.filter(|call| call.stage == calls::Stage::Ringing);
        let sound = ringing.map(|call| match call.is_ours {
            true => Sound::OutgoingRing,
            false => Sound::IncomingRing,
        });
        sounds::ring(sound, cx);
        cx.notify();
    }

    /// The button for it, which does what the key does.
    fn hold_button(&self, is_held: bool) {
        set_held(&self.wishes, |now| &mut now.is_button_held, is_held);
    }

    /// Whoever hears us only once the key's held.
    fn is_held_to_talk(&self) -> bool {
        self.wishes.borrow().choice.sent() == Sent::Held
    }

    /// For the key that's held to talk: during a call, and only then.
    fn listen(&mut self) {
        let wishes = self.wishes.borrow();
        let key = wishes.choice.held_key().filter(|_| self.now.borrow().is_some());
        let hold = key.and_then(Hold::named);
        drop(wishes);
        if hold == self.held {
            return;
        }
        self.held = hold;
        // The one before may still be down.
        set_held(&self.wishes, |now| &mut now.is_key_held, false);
        let keyboard = self.keyboard.get_or_insert_with(|| {
            let wishes = self.wishes.clone();
            Keyboard::new(shell::app(), Place::Desktop, move |heard| {
                if let keyboard::Heard::Held(is_held) = heard {
                    set_held(&wishes, |now| &mut now.is_key_held, is_held);
                }
            })
        });
        // Whether it can be heard is for the settings to say.
        drop(keyboard.hold(hold));
    }
}

fn set_held(wishes: &watch::Sender<Wishes>, which: fn(&mut Wishes) -> &mut bool, is_held: bool) {
    wishes.send_if_modified(|now| std::mem::replace(which(now), is_held) != is_held);
}

/// What's chosen is what's wished for. Whether any of it is new.
fn follow(wishes: &mut Wishes, settings: &Settings) -> bool {
    let server = settings.server();
    let all = [(What::Voice, &settings.volumes), (What::ScreenSound, &settings.stream_volumes)];
    let volumes = all.into_iter().flat_map(|(what, volumes)| {
        volumes.on(&server).into_iter().map(move |(who, volume)| ((who, what), volume))
    });
    let next = Wishes {
        choice: settings.voice.clone(),
        muting: settings.muting,
        volumes: volumes.collect(),
        quality: settings.view_quality,
        ..wishes.clone()
    };
    let is_new = next != *wishes;
    *wishes = next;
    is_new
}

/// Nobody hears us any more, or they do again.
pub fn toggle_silent(cx: &mut App) {
    cx.change_settings(|settings| settings.muting.toggle_silent());
    let is_silent = cx.settings().muting.is_silent();
    sounds::play(if is_silent { Sound::Mute } else { Sound::Unmute }, cx);
}

pub fn toggle_deafened(cx: &mut App) {
    cx.change_settings(|settings| settings.muting.toggle_deafened());
    let is_deafened = cx.settings().muting.is_deafened();
    sounds::play(if is_deafened { Sound::Deafen } else { Sound::Undeafen }, cx);
}

/// What's heard as a call goes on from how it was.
fn sounds_of(before: Option<&Now>, now: Option<&Now>) -> Vec<Sound> {
    let is_in = |it: &&Now| it.stage != Stage::Joining;
    let (before, now) = (before.filter(is_in), now.filter(is_in));
    let (Some(before), Some(now)) =
        (before.filter(|it| now.is_none_or(|now| now.call == it.call)), now)
    else {
        // Into another one: that's one sound.
        return match (before, now) {
            (_, Some(_)) => vec![Sound::UserJoin],
            // That's only the end if there's nothing else.
            (_, None) => Vec::new(),
        };
    };
    let has = |it: &Now, who: &str| it.others.iter().any(|one| one.id == who);
    let comes = now.others.iter().any(|one| !has(before, &one.id));
    let goes = before.others.iter().any(|one| !has(now, &one.id));
    [
        (comes, Sound::UserJoin),
        (goes, Sound::UserLeave),
        (now.is_held && !before.is_held, Sound::PushToTalkOn),
        (!now.is_held && before.is_held, Sound::PushToTalkOff),
    ]
    .into_iter()
    .filter_map(|(is_so, sound)| is_so.then_some(sound))
    .collect()
}

/// As whoever's logged in knows them.
fn name_of(who: &Somebody, home: &Home) -> SharedString {
    let directory = home.directory();
    let name = directory.name(who.id);
    if name.is_empty() { who.name.clone().into() } else { name.to_owned().into() }
}

/// Over a chat: calls whoever's in it. `label`: for who can't see it. `says`: what it does. `can`: whether it does just now.
pub fn call_button(
    (label, says): (SharedString, SharedString),
    can: bool,
    press: impl Fn(&Calls) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Option<Stateful<Div>> {
    if !Sessions::of(cx).read(cx).config().has_calls {
        return None;
    }
    let calls = Home::of(cx)?.read(cx).calling()?.read(cx).calls().clone();
    let is_busy = calls.now().is_some();
    let says = if is_busy { cx.t("chat.dm.alreadyInCall") } else { says };
    let is = if is_busy || !can { Is::Disabled } else { Is::Off };
    let under = colour(cx.colours().online);
    let press = move |_: &ClickEvent, _: &mut Window, _: &mut App| press(&calls);
    Some(header_button(
        ("call", icon::PHONE),
        (label, says),
        is,
        Under::Chat(under),
        press,
        window,
        cx,
    ))
}

/// Where a call's shown.
fn route_of(with: &With) -> Route {
    match with {
        With::Person(who) => Route::Direct(who.id),
        With::Group { id, .. } => Route::Group(id.clone()),
    }
}

/// None if there isn't such a group.
fn group_title(id: &str, home: &Home, cx: &App) -> Option<SharedString> {
    let directory = home.directory();
    Some(directory.group_title(directory.group(id)?, cx.language()).into())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use voicaw_call::{Allowed, Camera, Person};

    use super::*;

    fn person(id: &str) -> Person {
        Person {
            id: id.into(),
            name: String::new(),
            is_muted: false,
            camera: Camera::Off,
            shares_screen: false,
            watches: None,
        }
    }

    fn at(stage: Stage, others: &[&str], is_held: bool) -> Now {
        Now {
            call: "one".into(),
            stage,
            me: "1".into(),
            session: String::new(),
            others: others.iter().map(|id| person(id)).collect(),
            sights: Vec::new(),
            speaking: HashSet::new(),
            is_held,
            trouble: None,
            failures: 0,
            allowed: Allowed::default(),
            limit: Limit::NONE,
            has_camera: false,
            camera_trouble: None,
            has_screen: false,
            screen_trouble: None,
        }
    }

    #[test]
    fn one_looks_at_what_there_is() {
        let mut now = at(Stage::Connected, &["2", "3"], false);
        now.others[0].shares_screen = true;
        now.others[1].camera = Camera::On;
        let mut looking = Looking::default();
        looking.watch(Some("2"));
        assert_eq!(looking.stage(), Some((What::Screen, "2")));
        looking.focus(Some("3"));
        looking.follow(Some(&now));
        // The screen goes on beside it.
        assert_eq!((looking.stage(), looking.watching()), (Some((What::Camera, "3")), Some("2")));
        now.others[1].camera = Camera::Paused;
        looking.follow(Some(&now));
        assert_eq!(looking.focused(), Some("3"));
        now.others[1].camera = Camera::Off;
        looking.follow(Some(&now));
        assert_eq!(looking.stage(), Some((What::Screen, "2")));
        // To another screen from a camera that's large.
        now.others[1].camera = Camera::On;
        looking.focus(Some("3"));
        looking.watch(Some("2"));
        assert_eq!(looking.focused(), None);
        now.others[0].shares_screen = false;
        looking.follow(Some(&now));
        assert_eq!(looking, Looking::default());
        looking.focus(Some("3"));
        looking.follow(None);
        assert_eq!(looking.stage(), None);
    }

    #[test]
    fn our_own_camera_is_one_of_them() {
        let mut now = at(Stage::Connected, &["2", "3"], false);
        now.others[1].camera = Camera::On;
        assert_eq!(now.cameras().collect::<Vec<_>>(), ["3"]);
        now.has_camera = true;
        assert_eq!(now.cameras().collect::<Vec<_>>(), ["1", "3"]);
        let mut looking = Looking::default();
        looking.focus(Some("1"));
        looking.follow(Some(&now));
        assert_eq!(looking.stage(), Some((What::Camera, "1")));
        now.has_camera = false;
        looking.follow(Some(&now));
        assert_eq!(looking.stage(), None);
    }

    #[test]
    fn our_own_screen_is_watched_while_its_shared() {
        let mut now = at(Stage::Connected, &["2"], false);
        let mut looking = Looking::default();
        looking.watch(Some("1"));
        looking.follow(Some(&now));
        assert_eq!(looking.stage(), None);
        now.has_screen = true;
        looking.watch(Some("1"));
        looking.follow(Some(&now));
        assert_eq!(looking.stage(), Some((What::Screen, "1")));
        now.has_screen = false;
        looking.follow(Some(&now));
        assert_eq!(looking.stage(), None);
    }

    #[test]
    fn a_camera_is_only_on_in_its_call() {
        let on = || Some(Wished { call: "one".into(), press: 1 });
        let mut wishes = Wishes { camera: on(), ..Wishes::default() };
        assert!(!wishes.is_in(Some("one")) && wishes.camera == on());
        assert!(wishes.is_in(Some("another")) && wishes.camera.is_none());
        assert!(!wishes.is_in(None));
        wishes.camera = on();
        assert!(wishes.is_in(None) && wishes.camera.is_none());
        let source = Source::This(voicaw_screen::Id::Window(1));
        let shared = || {
            on().map(|wished| Shared { wished, source, quality: Default::default(), sound: None })
        };
        wishes.screen = shared();
        assert!(!wishes.is_in(Some("one")) && wishes.screen == shared());
        assert!(wishes.is_in(Some("another")) && wishes.screen.is_none());
    }

    #[test]
    fn a_call_is_heard_to_change() {
        use Stage::{Connected, Joining, Reconnecting};
        let joining = at(Joining, &[], false);
        let alone = at(Connected, &[], false);
        let both = at(Connected, &["2"], false);
        let held = at(Connected, &["2"], true);
        let lost = at(Reconnecting, &["2"], false);
        let another = Now { call: "two".into(), ..both.clone() };
        for (before, now, heard) in [
            (None, Some(&joining), vec![]),
            (Some(&joining), Some(&alone), vec![Sound::UserJoin]),
            (Some(&joining), Some(&both), vec![Sound::UserJoin]),
            (Some(&joining), None, vec![]),
            (Some(&alone), Some(&both), vec![Sound::UserJoin]),
            (Some(&both), Some(&alone), vec![Sound::UserLeave]),
            (Some(&both), Some(&held), vec![Sound::PushToTalkOn]),
            (Some(&held), Some(&both), vec![Sound::PushToTalkOff]),
            (Some(&both), Some(&lost), vec![]),
            (Some(&lost), Some(&both), vec![]),
            (Some(&both), None, vec![]),
            (Some(&both), Some(&another), vec![Sound::UserJoin]),
        ] {
            assert_eq!(sounds_of(before, now), heard, "{before:?} {now:?}");
        }
    }
}
