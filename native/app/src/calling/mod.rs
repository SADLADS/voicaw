//! Calls, for as long as somebody's logged in: `Calls` says which to be in, and this is in it. Around that it holds the
//! key that's held to talk, keeps the screen on, and plays the sounds of it all.

pub mod bar;
pub(crate) mod controls;
mod face;
mod microphone;
mod mix;
pub mod panel;
pub mod ringing;
pub mod room;
mod volume;
pub mod ways;

use std::sync::{Arc, LazyLock};

use gpui::{
    App, AppContext, ClickEvent, Context, Div, Entity, SharedString, Stateful, Task, Window,
};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use voicaw_client::calls::{self, Calls, Order, Somebody, With};
use voicaw_client::pages::Route;
use voicaw_client::settings::Settings;
use voicaw_client::sounds::Sound;
use voicaw_client::voice::Sent;
use voicaw_desktop::Place;
use voicaw_desktop::awake::Awake;
use voicaw_desktop::keyboard::{self, Keyboard};
use voicaw_desktop::keys::Hold;

use self::room::{Now, Stage, Wishes};
use crate::assets::icon;
use crate::header_button::{Is, header_button};
use crate::home::Home;
use crate::look::Looks;
use crate::session::Sessions;
use crate::shell;
use crate::sounds;
use crate::ui::colour;
use crate::video::Heard;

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
                let done = this.calls.hang_up();
                async move {
                    if let Some(done) = done {
                        let _ = done.await;
                    }
                }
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

    /// Before logging out: done once the server knows, which it only learns from whoever's logged in.
    pub fn hang_up(&self) -> Option<JoinHandle<()>> {
        self.calls.hang_up()
    }

    /// Something's chosen, or somebody's muted.
    pub(crate) fn follow_settings(cx: &mut App) {
        // After whatever's changing them.
        cx.defer(|cx| {
            let calling = Home::of(cx).and_then(|home| home.read(cx).calling().cloned());
            let Some(calling) = calling else { return };
            calling.update(cx, |this, cx| {
                this.wishes.send_if_modified(|now| follow(now, cx.settings()));
                this.listen();
            });
        });
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let now = self.now();
        self.listen();
        if now.is_none() {
            self.awake = None;
        } else if self.awake.is_none() {
            self.awake = Some(shell::keep_awake(cx.t("calls.group.inTheCall")));
        }
        let before = std::mem::replace(&mut self.before, now.clone());
        let failures = |now: &Option<Now>| now.as_ref().map_or(0, |now| now.failures);
        if failures(&now) > failures(&before) {
            // Being heard again is trying it again.
            cx.change_settings(|settings| settings.muting.mute());
        }
        let is_heard = !cx.settings().muting.is_silent();
        for sound in sounds_of(before.as_ref(), now.as_ref()) {
            // What's sent while the key's held is only worth a sound if it's heard.
            if is_heard || !matches!(sound, Sound::PushToTalkOn | Sound::PushToTalkOff) {
                sounds::play(sound, cx);
            }
        }
        cx.notify();
    }

    /// There's another call, or none, or it's been answered.
    fn rings(&mut self, cx: &mut Context<Self>) {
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
    let next = Wishes {
        choice: settings.voice.clone(),
        muting: settings.muting,
        volumes: settings.volumes.on(&settings.server()),
        ..*wishes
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
            (Some(_), None) => vec![Sound::Disconnect],
            (None, None) => Vec::new(),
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
    Some(header_button(("call", icon::PHONE), (label, says), is, under, press, window, cx))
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

    use voicaw_call::{Camera, Person};

    use super::*;

    fn at(stage: Stage, others: &[&str], is_held: bool) -> Now {
        let person = |id: &&str| Person {
            id: (*id).into(),
            name: String::new(),
            is_muted: false,
            camera: Camera::Off,
            shares_screen: false,
            watches: None,
        };
        let others = others.iter().map(person).collect();
        let speaking = HashSet::new();
        Now { call: "one".into(), stage, others, speaking, is_held, trouble: None, failures: 0 }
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
            (Some(&lost), None, vec![Sound::Disconnect]),
            (Some(&both), None, vec![Sound::Disconnect]),
            (Some(&both), Some(&another), vec![Sound::UserJoin]),
        ] {
            assert_eq!(sounds_of(before, now), heard, "{before:?} {now:?}");
        }
    }
}
