//! Our own screen, or a window of it, on its way into the call (`startScreenShare` in `client/src/voice/voiceClient.js`).
//!
//! Unlike a camera it doesn't come back by itself: once it's over, it's only shared again when somebody asks.

use std::convert::Infallible;
use std::sync::Arc;

use tokio::sync::{oneshot, watch};
use tokio::task::spawn_blocking;
use voicaw_call::{Allowed, Call, ScreenSound, Showing, What, picture};
use voicaw_client::calls::BITS_PER_SECOND;
use voicaw_client::streaming::{Limit, Quality};
use voicaw_sound::Whose;

use super::room::{Inside, Unshared, Wished, Wishes, see};
use super::sending::{Shows, sending};
use super::sight::Sight;
use super::ways::Source;

/// What's to be shared, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shared {
    pub wished: Wished,
    pub source: Source,
    pub quality: Quality,
    /// Whose sound goes with it, if any does.
    pub sound: Option<Whose>,
}

struct On {
    press: usize,
    /// None once it's being ended.
    sharing: Option<Box<dyn Send>>,
    sound: Option<Box<dyn Send>>,
    /// Fails when there's nothing more to come: the window's closed, or the desktop has ended it.
    over: oneshot::Receiver<()>,
}

impl On {
    /// Nothing's seen or heard after this.
    async fn off(mut self) {
        let both = (self.sharing.take(), self.sound.take());
        let _ = spawn_blocking(move || drop(both)).await;
    }
}

impl Drop for On {
    fn drop(&mut self) {
        // The call's over. That's waited for elsewhere.
        if let Some(sharing) = self.sharing.take() {
            let both = (sharing, self.sound.take());
            spawn_blocking(move || drop(both));
        }
    }
}

/// For as long as the call lasts.
pub(super) async fn share(
    call: &Call,
    (id, limit): (&str, Limit),
    inside: &Arc<Inside>,
    mut allowed: watch::Receiver<Allowed>,
) -> Infallible {
    let mut wishes = inside.wishes.clone();
    let mut on: Option<On> = None;
    // The last that ended, or never came.
    let mut done = None;
    loop {
        let wished = wishes.borrow_and_update().screen.clone();
        let may_be = allowed.borrow_and_update().screen;
        let wished = wished.filter(|it| it.wished.call == id && done != Some(it.wished.press));
        let is_wanted = |on: &On| wished.as_ref().is_some_and(|it| it.wished.press == on.press);
        if let Some(it) = on.take_if(|it| !may_be || !is_wanted(it)) {
            done = Some(it.press);
            end(call, inside, it).await;
            continue;
        }
        if let (true, Some(wished), None) = (may_be, &wished, &on) {
            let press = wished.wished.press;
            inside.change(|now| now.screen_trouble = None);
            let started = tokio::select! {
                started = start(call, inside, wished, limit) => started,
                // The desktop may still be asking which.
                () = unwanted(inside, &allowed, wished) => {
                    // It may just have begun.
                    let _ = call.stop(What::Screen).await;
                    continue;
                }
            };
            match started {
                Ok(Some(mut it)) => {
                    inside.change(|now| now.has_screen = true);
                    if let Some(whose) = wished.sound {
                        it.sound = hear(call, inside, whose).await;
                        if it.sound.is_none() {
                            let why = Some((press, Unshared::Sound));
                            inside.change(|now| now.screen_trouble = why);
                        }
                    }
                    on = Some(it);
                }
                Ok(None) => done = Some(press),
                Err(Failed) => {
                    done = Some(press);
                    let why = Some((press, Unshared::Screen));
                    inside.change(|now| now.screen_trouble = why);
                }
            }
            continue;
        }
        let over = async {
            match &mut on {
                Some(it) => drop((&mut it.over).await),
                None => std::future::pending().await,
            }
        };
        let is_over = tokio::select! {
            changed = wishes.changed() => match changed {
                Ok(()) => false,
                // Whoever's wishes these are has gone, and the call goes with them.
                Err(_) => std::future::pending().await,
            },
            Ok(()) = allowed.changed() => false,
            () = over => true,
        };
        if is_over && let Some(it) = on.take() {
            done = Some(it.press);
            end(call, inside, it).await;
        }
    }
}

async fn end(call: &Call, inside: &Inside, on: On) {
    on.off().await;
    inside.change(|now| now.has_screen = false);
    let _ = call.stop(What::Screen).await;
    let _ = call.stop(What::ScreenSound).await;
}

/// Until it isn't to be shared any more, or something else is.
async fn unwanted(inside: &Inside, allowed: &watch::Receiver<Allowed>, wished: &Shared) {
    let (mut wishes, mut allowed) = (inside.wishes.clone(), allowed.clone());
    let press = |it: &Shared| it.wished.press;
    let is_other = |now: &Wishes| now.screen.as_ref().map(press) != Some(press(wished));
    let is_gone = tokio::select! {
        other = wishes.wait_for(is_other) => other.is_err(),
        forbidden = allowed.wait_for(|now| !now.screen) => forbidden.is_err(),
    };
    if is_gone {
        std::future::pending().await
    }
}

/// None if it can't be.
async fn hear(call: &Call, inside: &Arc<Inside>, whose: Whose) -> Option<Box<dyn Send>> {
    let sound = ScreenSound::default();
    let (inside, mut sends) = (inside.clone(), sound.clone());
    let on_sound = Box::new(move |samples: &[[f32; 2]]| sends.send(samples));
    let hearing = spawn_blocking(move || inside.ways.others(whose, on_sound)).await.ok()?.ok()?;
    if call.share_sound(&sound, BITS_PER_SECOND).await.is_err() {
        let _ = spawn_blocking(move || drop(hearing)).await;
        return None;
    }
    Some(hearing)
}

struct Failed;

/// None if the desktop asked, and the person chose nothing.
async fn start(
    call: &Call,
    inside: &Arc<Inside>,
    wished: &Shared,
    limit: Limit,
) -> Result<Option<On>, Failed> {
    let shown = Shows::default();
    let (mut sends, sent) = sending(&shown);
    let (there, over) = oneshot::channel::<()>();
    let on_picture = Box::new(move |it: voicaw_screen::Picture<'_>| {
        let _there = &there;
        let size = (it.width, it.height);
        let brightness = (it.brightness, it.brightness_row);
        sends.next(picture(size, brightness, (it.colour, it.colour_row), size));
    });
    let quality = wished.quality.within(limit);
    let (height, per_second) = (quality.height.pixels(), quality.rate.per_second());
    let taken = voicaw_screen::Quality { height, per_second };
    let (press, theirs) = (wished.wished.press, inside.clone());
    let on_trouble = Box::new(move |why| {
        theirs.change(|now| now.screen_trouble = Some((press, Unshared::Game(why))));
    });
    let sharing = inside.ways.screen(wished.source, taken, on_picture, on_trouble);
    let Some(sharing) = sharing.await.map_err(|_| Failed)? else { return Ok(None) };
    let on = On { press, sharing: Some(sharing), sound: None, over };
    let bits_per_second = quality.bits_per_second();
    let show = async |(width, height)| {
        call.show_screen(&Showing { width, height, per_second, bits_per_second }).await
    };
    let Some(pictures) = sent.show(show).await else {
        on.off().await;
        return Err(Failed);
    };
    let sight = Sight::of_ours(call.own_id(), What::Screen);
    tokio::spawn(see(sight, pictures, inside.clone()));
    Ok(Some(on))
}
