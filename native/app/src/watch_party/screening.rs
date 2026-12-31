//! A video of the guild's own media server, as a party watches it (`voice/mediaElementPlayer.js`): it's told what to do as
//! YouTube's player is. It comes straight from there, whole or in pieces that are converted while it's watched.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Context, Corners, Entity, IntoElement, Pixels, Render, SharedString, Subscription, Task,
    Window, div, prelude::*, px,
};
use voicaw_client::attachment::{Stream, Want};
use voicaw_client::watch_party::{
    Do, Place, SOURCE_AGAIN, SOURCE_TRIES, Seen, Source, State, may_source_come, source,
};
use voicaw_video::{Error, Files, Pieces, Video};

use crate::look::Looks;
use crate::outside::outside;
use crate::session::Sessions;
use crate::video::{self, Changed, Opens, VideoView};

pub struct Screening {
    at: Place,
    view: Option<(Entity<VideoView>, Subscription)>,
    /// Which one it has, or waits for.
    item: Option<i64>,
    /// Until there's a view: where it's to begin, as it was at the time, and whether it's to play.
    begins: (f64, Instant),
    plays: bool,
    /// From 0 to 1.
    loud: f32,
    /// Its upper corners.
    round: Pixels,
    /// Why it can't be played. Then it waits to be loaded again.
    trouble: Option<SharedString>,
    _load: Task<()>,
}

impl Screening {
    pub fn new(at: Place, loud: f32) -> Self {
        Self {
            at,
            view: None,
            item: None,
            begins: (0., Instant::now()),
            plays: false,
            loud,
            round: px(0.),
            trouble: None,
            _load: Task::ready(()),
        }
    }

    pub fn trouble(&self) -> Option<&SharedString> {
        self.trouble.as_ref()
    }

    pub fn seen(&self, cx: &gpui::App) -> Seen {
        let Some((view, _)) = &self.view else {
            // One that can't be played isn't to be started again and again.
            let state = if self.item.is_some() { State::Loading } else { State::Waiting };
            return Seen { state, at: self.begin(), duration: 0. };
        };
        let status = view.read(cx).status();
        let state = match status {
            _ if status.ended => State::Ended,
            _ if status.waiting || status.about.is_none() => State::Loading,
            _ if status.playing => State::Playing,
            _ => State::Paused,
        };
        let length = status.about.and_then(|about| about.length).unwrap_or_default();
        Seen { state, at: status.at.as_secs_f64(), duration: length.as_secs_f64() }
    }

    /// `item`: the party's.
    pub fn tell(&mut self, what: Do, item: i64, cx: &mut Context<Self>) {
        if let Do::Load { from, plays } = what {
            self.plays = plays;
            self.load(item, from, cx);
            return;
        }
        if let Some((view, _)) = &self.view {
            view.update(cx, |view, cx| match what {
                Do::Play => view.play(cx),
                Do::Pause => view.pause(cx),
                Do::Seek(to) => view.seek(time(to), cx),
                Do::Load { .. } => {}
            });
            return;
        }
        match what {
            Do::Seek(to) => self.begins = (to, Instant::now()),
            Do::Play | Do::Pause => {
                self.begins = (self.begin(), Instant::now());
                self.plays = what == Do::Play;
            }
            Do::Load { .. } => {}
        }
    }

    pub fn set_loudness(&mut self, loud: f32, cx: &mut Context<Self>) {
        self.loud = loud;
        if let Some((view, _)) = &self.view {
            view.update(cx, |view, _| view.set_own_loudness(loud));
        }
    }

    pub fn set_round(&mut self, round: Pixels, cx: &mut Context<Self>) {
        self.round = round;
        if let Some((view, _)) = &self.view {
            view.update(cx, |view, _| view.set_corners(self.corners()));
        }
    }

    fn corners(&self) -> Corners<Pixels> {
        Corners { top_left: self.round, top_right: self.round, ..Corners::default() }
    }

    /// Where it's to begin by now: the others don't wait.
    fn begin(&self) -> f64 {
        let (from, since) = self.begins;
        if self.plays { from + since.elapsed().as_secs_f64() } else { from }
    }

    fn load(&mut self, item: i64, from: f64, cx: &mut Context<Self>) {
        self.item = Some(item);
        self.begins = (from, Instant::now());
        (self.view, self.trouble) = (None, None);
        let server = Sessions::of(cx).read(cx).server().cloned();
        let at = self.at;
        // Another load drops this one.
        self._load = cx.spawn(async move |this, cx| {
            let Some(server) = server else { return };
            let mut tries = 1;
            let found = loop {
                match source(&server, at, item).await {
                    Err(failure) if tries < SOURCE_TRIES && may_source_come(&failure) => {
                        tries += 1;
                        cx.background_executor().timer(SOURCE_AGAIN).await;
                    }
                    found => break found,
                }
            };
            // Gone with its player.
            let _ = this.update(cx, |this, cx| match found {
                Ok(source) => this.show(source, cx),
                Err(failure) => {
                    this.fail(failure.answer["error"].as_str().map(|it| it.to_owned().into()), cx);
                }
            });
        });
        cx.notify();
    }

    fn show(&mut self, source: Source, cx: &mut Context<Self>) {
        let (from, loud, plays) = (time(self.begin()), self.loud, self.plays);
        let view = cx.new(|cx| VideoView::steered(opens(source, from), from, loud, cx));
        let changes = cx.subscribe(&view, |this, view, _: &Changed, cx| {
            if view.read(cx).status().failed.is_some() {
                this.fail(None, cx);
            }
        });
        view.update(cx, |view, _| view.set_corners(self.corners()));
        if plays {
            view.update(cx, |view, cx| view.play(cx));
        }
        self.view = Some((view, changes));
        cx.notify();
    }

    /// `why`: the server's words, if it had any.
    fn fail(&mut self, why: Option<SharedString>, cx: &mut Context<Self>) {
        self.view = None;
        self.trouble = Some(why.unwrap_or_else(|| cx.t("voice.watchParty.media.cantPlay")));
        cx.notify();
    }
}

impl Render for Screening {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().absolute().inset_0().children(self.view.as_ref().map(|(view, _)| view.clone()))
    }
}

fn time(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds).unwrap_or_default()
}

/// `from`: where it's to begin, so that nothing before it is converted.
fn opens(source: Source, from: Duration) -> Opens {
    Arc::new(move |graphics_card, want: &Want| {
        let outside = outside().ok_or_else(|| Error::File(std::io::ErrorKind::NotFound.into()))?;
        match &source {
            Source::File(address) => {
                let file = outside.stream(address, want).map_err(Error::File)?;
                video::open(file, graphics_card)
            }
            Source::Hls(address) => {
                let mut reel = outside.reel(address, want).map_err(Error::File)?;
                let pieces = Pieces { starts: reel.starts().into(), length: reel.length() };
                let files: Box<dyn Stream> = Box::new(Files::new(move |piece| reel.fetch(piece)));
                let decoder = video::decoder().map_err(Error::Stopped)?;
                Video::open_pieces(&decoder, files, pieces, from, graphics_card)
            }
        }
    })
}
