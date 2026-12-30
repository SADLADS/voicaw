//! Calls, for as long as somebody's logged in: `Calls` says which to be in, and this is in it. Around that it holds the
//! key that's held to talk, and keeps the screen on.

mod microphone;
mod mix;
pub mod room;
pub mod ways;

use std::sync::{Arc, LazyLock};

use gpui::{App, AppContext, Context, Entity, Task};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use voicaw_client::calls::{Calls, Order};
use voicaw_desktop::Place;
use voicaw_desktop::awake::Awake;
use voicaw_desktop::keyboard::{self, Keyboard};
use voicaw_desktop::keys::Hold;

use self::room::{Now, Trouble, Wishes};
use crate::home::Home;
use crate::look::Looks;
use crate::shell;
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
    trouble: Option<Trouble>,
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
        let wishes =
            Wishes { choice: settings.voice.clone(), muting: settings.muting, is_key_held: false };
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
                trouble: None,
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
            let (choice, muting) = (cx.settings().voice.clone(), cx.settings().muting);
            calling.update(cx, |this, _| {
                this.wishes.send_if_modified(|now| {
                    let is_new = now.choice != choice || now.muting != muting;
                    (now.choice, now.muting) = (choice, muting);
                    is_new
                });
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
        let trouble = now.and_then(|now| now.trouble);
        let is_new = trouble != std::mem::replace(&mut self.trouble, trouble);
        if is_new && trouble.is_some() {
            // Being heard again is trying it again.
            cx.change_settings(|settings| settings.muting.mute());
        }
        cx.notify();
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
        hold_key(&self.wishes, false);
        let keyboard = self.keyboard.get_or_insert_with(|| {
            let wishes = self.wishes.clone();
            Keyboard::new(shell::app(), Place::Desktop, move |heard| {
                if let keyboard::Heard::Held(is_held) = heard {
                    hold_key(&wishes, is_held);
                }
            })
        });
        // Whether it can be heard is for the settings to say.
        drop(keyboard.hold(hold));
    }
}

fn hold_key(wishes: &watch::Sender<Wishes>, is_held: bool) {
    wishes.send_if_modified(|now| std::mem::replace(&mut now.is_key_held, is_held) != is_held);
}
