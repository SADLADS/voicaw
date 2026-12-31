//! What we say, on its way into the call (`syncMicrophone` in `client/src/voice/voiceClient.js`, `pushToTalk.js`).
//!
//! The microphone's only on while we can be heard. Whatever changes it goes one after the other, each time by what's
//! wanted by then: never still heard after being muted.

use std::convert::Infallible;
use std::mem;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::sync::watch;
use tokio::task::spawn_blocking;
use tokio::time::{Instant, sleep, sleep_until};
use voicaw_call::{Allowed, Call, Speaking, Voice, What};
use voicaw_client::voice::{Choice, Noise, Sent};
use voicaw_sound::{ALWAYS_OPEN_DB, Error, Heard, Opens, Settings};

use super::room::{Inside, Trouble, Wishes};
use super::ways::{Hears, OnHeard};

/// Before looking for another microphone once one's gone: one that keeps failing isn't opened without end.
const AGAIN: Duration = Duration::from_millis(300);

fn settings(choice: &Choice, is_held_back: bool) -> Settings {
    Settings {
        echo_cancelling: choice.echo_cancelling,
        automatic_gain: choice.automatic_gain,
        noise: match choice.noise {
            Noise::Standard => voicaw_sound::Noise::Standard,
            Noise::Strong => voicaw_sound::Noise::Strong,
            Noise::Browser => voicaw_sound::Noise::WebRtc,
            Noise::Off => voicaw_sound::Noise::Off,
        },
        volume: choice.input_volume(),
        gate: match choice.sent() {
            Sent::Speech => Opens::ForSpeech,
            Sent::Loud(loud) => Opens::From(loud),
            // The key decides instead.
            Sent::Held => Opens::From(ALWAYS_OPEN_DB),
        },
        is_held_back,
    }
}

/// The key that's held to talk.
#[derive(Default)]
struct Key {
    was_held: bool,
    /// It's been let go, and until then it still counts.
    until: Option<Instant>,
}

impl Key {
    fn is_held_back(&mut self, wishes: &Wishes, now: Instant) -> bool {
        if wishes.choice.sent() != Sent::Held {
            *self = Self::default();
            return false;
        }
        if wishes.is_held() {
            *self = Self { was_held: true, until: None };
            return false;
        }
        if mem::take(&mut self.was_held) {
            self.until = Some(now + wishes.choice.held_for());
        }
        self.until = self.until.filter(|until| *until > now);
        self.until.is_none()
    }
}

struct On {
    /// None once it's being turned off.
    microphone: Option<Box<dyn Hears>>,
    chosen: Option<String>,
    settings: Settings,
}

impl On {
    /// Nothing's heard after this.
    async fn off(mut self) {
        let microphone = self.microphone.take();
        let _ = spawn_blocking(move || drop(microphone)).await;
    }
}

impl Drop for On {
    fn drop(&mut self) {
        // The call's over. That's waited for elsewhere.
        if let Some(microphone) = self.microphone.take() {
            spawn_blocking(move || drop(microphone));
        }
    }
}

/// For as long as the call lasts.
pub(super) async fn speak(
    call: &Call,
    inside: &Arc<Inside>,
    mut allowed: watch::Receiver<Allowed>,
    mut bits: watch::Receiver<u64>,
) -> Infallible {
    let mut wishes = inside.wishes.clone();
    let mut voice: Arc<OnceLock<Voice>> = Arc::default();
    let mut sent_with = *bits.borrow();
    let (lose, mut lost) = unbounded_channel();
    let mut on: Option<On> = None;
    let mut key = Key::default();
    let mut has_failed = false;
    loop {
        let wished = wishes.borrow_and_update().clone();
        // Muted, and to be heard again: it's tried once more.
        has_failed &= !wished.muting.is_silent();
        let is_wanted =
            allowed.borrow_and_update().voice && !wished.muting.is_silent() && !has_failed;
        let new_bits = *bits.borrow_and_update();
        if new_bits != sent_with {
            sent_with = new_bits;
            if voice.get().is_some() {
                // It can only be sent anew. If the old one can't be stopped the call's lost, and everything is sent anew.
                if let Some(it) = on.take() {
                    it.off().await;
                    inside.speaks(&call.own_id(), false);
                }
                let _ = call.stop(What::Voice).await;
                voice = Arc::default();
                continue;
            }
        }
        let chosen = &wished.choice.microphone;
        let is_held_back = key.is_held_back(&wished, Instant::now());
        let is_held = !is_held_back && wished.choice.sent() == Sent::Held;
        inside.change(|now| now.is_held = is_held);
        let settings = settings(&wished.choice, is_held_back);
        if !is_wanted && let Some(voice) = voice.get() {
            voice.mute(true);
        }
        if let Some(it) = on.take_if(|it| !is_wanted || it.chosen != *chosen) {
            it.off().await;
            inside.speaks(&call.own_id(), false);
            // It may take a while: what's wanted now?
            continue;
        }
        if let Some(on) = &mut on
            && on.settings != settings
            && let Some(microphone) = &on.microphone
        {
            microphone.set(settings.clone());
            on.settings = settings.clone();
        }
        if is_wanted && on.is_none() {
            let heard = hears(call.own_id(), inside.clone(), voice.clone(), lose.clone());
            let turned_on =
                turn_on(call, inside, (chosen.clone(), settings), heard, (&voice, new_bits)).await;
            if matches!(turned_on, Err(Off::NotSent)) && inside.was_lost().await {
                // There's nothing wrong with the microphone.
                continue;
            }
            has_failed = turned_on.is_err();
            let trouble = match turned_on {
                Ok(it) => {
                    on = Some(it);
                    None
                }
                Err(Off::Broken(why)) => Some(why),
                Err(Off::NotSent) => Some(Trouble::Failed),
            };
            inside.change(|now| {
                now.trouble = trouble;
                now.failures += usize::from(trouble.is_some());
            });
            continue;
        }
        tokio::select! {
            changed = wishes.changed() => if changed.is_err() {
                // Whoever's wishes these are has gone, and the call goes with them.
                std::future::pending().await
            },
            Ok(()) = allowed.changed() => {}
            // A call's never does.
            Ok(()) = bits.changed() => {}
            Some(()) = lost.recv() => {
                if let Some(it) = on.take() {
                    it.off().await;
                }
                inside.speaks(&call.own_id(), false);
                sleep(AGAIN).await;
                // One that was turned off while it was going.
                while lost.try_recv().is_ok() {}
            }
            () = sleep_until(key.until.unwrap_or_else(Instant::now)), if key.until.is_some() => {}
            else => {}
        }
    }
}

/// Why it isn't on.
enum Off {
    Broken(Trouble),
    /// It would be, but the server doesn't take what it hears.
    NotSent,
}

impl From<Error> for Off {
    fn from(why: Error) -> Self {
        Self::Broken(match why {
            Error::NotAllowed => Trouble::Blocked,
            Error::NoDevice => Trouble::Missing,
            Error::Busy | Error::Other(_) => Trouble::Failed,
        })
    }
}

async fn turn_on(
    call: &Call,
    inside: &Inside,
    (chosen, settings): (Option<String>, Settings),
    heard: OnHeard,
    (voice, bits): (&OnceLock<Voice>, u64),
) -> Result<On, Off> {
    let (ways, device, with) = (inside.ways.clone(), chosen.clone(), settings.clone());
    let opening = spawn_blocking(move || ways.microphone(device.as_deref(), with, heard));
    let microphone = opening.await.map_err(|_| Off::Broken(Trouble::Failed))??;
    let on = On { microphone: Some(microphone), chosen, settings };
    match voice.get() {
        Some(voice) => voice.mute(false),
        None => match call.speak(bits).await {
            Ok(new) => drop(voice.set(new)),
            Err(_) => {
                on.off().await;
                return Err(Off::NotSent);
            }
        },
    }
    Ok(on)
}

/// On the microphone's own thread.
fn hears(
    own_id: String,
    inside: Arc<Inside>,
    voice: Arc<OnceLock<Voice>>,
    lose: UnboundedSender<()>,
) -> OnHeard {
    let (mut speaking, mut was_speaking) = (Speaking::default(), false);
    Box::new(move |heard| {
        let frame = match heard {
            Heard::Frame(frame, _) => frame,
            Heard::Lost => {
                // Fails when the call's over.
                let _ = lose.send(());
                return;
            }
        };
        // Asked each time: turning it off takes a moment.
        let is_silent = inside.wishes.borrow().muting.is_silent();
        if let Some(voice) = voice.get().filter(|_| !is_silent) {
            voice.send(frame);
        }
        let is_speaking = speaking.hears(frame) && !is_silent;
        if is_speaking != mem::replace(&mut was_speaking, is_speaking) {
            inside.speaks(&own_id, is_speaking);
        }
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// As `client/src/voice/pushToTalk.test.js`.
    #[test]
    fn it_is_sent_while_the_key_is_held_and_a_little_after() {
        let mut wishes = Wishes::default();
        let mut key = Key::default();
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        assert!(!key.is_held_back(&wishes, start), "without a key it's never held back");
        let choice = json!({ "is_push_to_talk": true, "push_to_talk_delay": 200 });
        wishes.choice = serde_json::from_value(choice).unwrap();
        assert!(key.is_held_back(&wishes, start));
        wishes.is_key_held = true;
        assert!(!key.is_held_back(&wishes, start));
        wishes.is_key_held = false;
        assert!(!key.is_held_back(&wishes, after(100)));
        assert!(!key.is_held_back(&wishes, after(299)));
        // Held again meanwhile, it goes on from there.
        wishes.is_key_held = true;
        assert!(!key.is_held_back(&wishes, after(299)));
        wishes.is_key_held = false;
        assert!(!key.is_held_back(&wishes, after(400)));
        assert_eq!(key.until, Some(after(600)));
        assert!(key.is_held_back(&wishes, after(600)));
        assert!(key.is_held_back(&wishes, after(601)));
        assert_eq!(settings(&wishes.choice, true).gate, Opens::From(ALWAYS_OPEN_DB));
    }
}
