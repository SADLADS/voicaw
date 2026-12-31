//! Soundboards while somebody's logged in (`voice/soundboard.js`): plays what's played in the voice channel this device is in,
//! remembers for a moment whose it was, and knows what there is to be played.

mod panel;

use std::collections::HashMap;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{AppContext, Context, Entity, Task, WeakEntity};
use voicaw_client::attachment::Stored;
use voicaw_client::server::News;
use voicaw_client::soundboard::{Board, LONGEST, Played, Sound, ask_boards, ask_sounds, sounds_of};
use voicaw_client::sounds::RATE;
use voicaw_video::Video;

use panel::Panel;
pub use panel::SoundboardButton;

use crate::calling::Calling;
use crate::home::Home;
use crate::look::Looks;
use crate::pictures::{self, Source};
use crate::session::Sessions;
use crate::sounds::{Clip, end_clips, play_clip};
use crate::video::{Shared, decoder};

/// How long it's shown whose sound it is.
pub const SHOWN: Duration = Duration::from_secs(3);

/// A sound somebody's just played, heard or not.
pub struct Effect {
    channel: i64,
    pub emoji: Option<String>,
    /// Another for every sound.
    pub number: usize,
    _ends: Task<()>,
}

/// To be observed.
pub struct Soundboard {
    calling: Entity<Calling>,
    /// Of the guilds they're known of.
    sounds: HashMap<i64, Vec<Sound>>,
    /// Of all their guilds that have some.
    boards: Vec<Board>,
    /// The guild whose are shown, and where.
    open: Option<(i64, WeakEntity<Panel>)>,
    asks: [Option<Task<()>>; 2],
    /// By who played it: a newer one is played instead.
    coming: HashMap<i64, Task<()>>,
    effects: HashMap<i64, Effect>,
    played: usize,
}

impl Soundboard {
    pub fn new(
        home: &Entity<Home>,
        calling: Entity<Calling>,
        cx: &mut Context<Home>,
    ) -> Entity<Self> {
        cx.new(|cx| {
            cx.subscribe(home, Self::hear).detach();
            cx.on_release(|_, cx| end_clips(cx)).detach();
            Self {
                calling,
                sounds: HashMap::new(),
                boards: Vec::new(),
                open: None,
                asks: [None, None],
                coming: HashMap::new(),
                effects: HashMap::new(),
                played: 0,
            }
        })
    }

    /// What somebody in this channel has just played.
    pub fn effect(&self, channel: i64, person: i64) -> Option<&Effect> {
        self.effects.get(&person).filter(|it| it.channel == channel)
    }

    /// None until they're known.
    pub fn sounds(&self, guild: i64) -> Option<&[Sound]> {
        self.sounds.get(&guild).map(Vec::as_slice)
    }

    /// Those of their other guilds.
    pub fn others(&self, guild: i64) -> impl Iterator<Item = &Board> {
        self.boards.iter().filter(move |it| it.guild != guild && !it.sounds.is_empty())
    }

    /// They're shown from now on, and asked for again whenever they may be others.
    fn show(&mut self, guild: i64, panel: WeakEntity<Panel>, cx: &mut Context<Self>) {
        self.open = Some((guild, panel));
        self.ask(true, cx);
    }

    /// `is_all`: also what's in the guild that's shown, which the server says by itself when it changes.
    fn ask(&mut self, is_all: bool, cx: &mut Context<Self>) {
        let open = self.open.as_ref().filter(|(_, panel)| panel.upgrade().is_some());
        let Some(guild) = open.map(|(guild, _)| *guild) else { return };
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        if is_all {
            let server = server.clone();
            self.asks[0] = Some(cx.spawn(async move |this, cx| {
                // Asked for again with the next connection.
                let Ok(sounds) = ask_sounds(&server, guild).await else { return };
                let _ = this.update(cx, |this, cx| {
                    this.sounds.insert(guild, sounds);
                    cx.notify();
                });
            }));
        }
        self.asks[1] = Some(cx.spawn(async move |this, cx| {
            let Ok(boards) = ask_boards(&server).await else { return };
            let _ = this.update(cx, |this, cx| {
                this.boards = boards;
                cx.notify();
            });
        }));
    }

    fn hear(&mut self, _: Entity<Home>, news: &Rc<News>, cx: &mut Context<Self>) {
        let News::Event { kind, body } = &**news else { return };
        let guild = body["guildId"].as_i64();
        match (kind.as_str(), guild) {
            ("guild_soundboard_play", _) => {
                if let Some(played) = Played::read(body) {
                    self.play(played, cx);
                }
            }
            ("guild_soundboard_update", Some(guild)) => {
                self.sounds.extend(sounds_of(body).map(|sounds| (guild, sounds)));
                self.ask(false, cx);
                cx.notify();
            }
            ("guild_remove", Some(guild)) => {
                self.sounds.remove(&guild);
                self.ask(false, cx);
                cx.notify();
            }
            ("guild_add", _) => self.ask(false, cx),
            // A new connection.
            ("presence_snapshot", _) => self.ask(true, cx),
            _ => {}
        }
    }

    fn play(&mut self, played: Played, cx: &mut Context<Self>) {
        let Played { channel, person, join, sound } = played;
        // Another device of theirs may be.
        if self.calling.read(cx).channel().is_none_or(|at| at.channel != channel) {
            return;
        }
        let ends = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN).await;
            let _ = this.update(cx, |this, cx| {
                this.effects.remove(&person);
                cx.notify();
            });
        });
        self.played += 1;
        let emoji = sound.emoji.clone();
        self.effects.insert(person, Effect { channel, emoji, number: self.played, _ends: ends });
        cx.notify();
        // Theirs before it ends, even if this one isn't heard.
        self.coming.remove(&person);
        play_clip(Some(person), None, cx);
        let settings = cx.settings();
        let loudness = settings.voice.played_volume(join) * sound.volume();
        if loudness > 0. && !settings.muting.is_deafened() {
            let clip = Self::clip(&sound, cx);
            let plays = cx.spawn(async move |this, cx| {
                let clip = clip.await;
                let _ = this.update(cx, |this, cx| {
                    this.coming.remove(&person);
                    if let Some(clip) = clip {
                        play_clip(Some(person), Some((clip, loudness)), cx);
                    }
                });
            });
            self.coming.insert(person, plays);
        }
    }

    /// Only here.
    fn preview(sound: &Sound, cx: &mut Context<Self>) {
        let loudness = cx.settings().voice.sounds_volume() * sound.volume();
        let clip = Self::clip(sound, cx);
        cx.spawn(async move |_, cx| {
            if let Some(clip) = clip.await {
                cx.update(|cx| play_clip(None, Some((clip, loudness)), cx));
            }
        })
        .detach();
    }

    /// None if it can't be had or played.
    fn clip(sound: &Sound, cx: &mut Context<Self>) -> Task<Option<Clip>> {
        let store = Sessions::of(cx).read(cx).config().s3_endpoint.clone();
        let file = pictures::file(&Source::Stored(Stored::Plain(sound.address(&store))), cx);
        cx.background_spawn(async move { read(file.await?) })
    }
}

/// Waits for the decoder.
fn read(file: Arc<Vec<u8>>) -> Option<Clip> {
    let most = (LONGEST.as_secs_f32() * RATE) as usize;
    let mut file = Video::open(&decoder().ok()?, Cursor::new(Shared(file)), false).ok()?;
    let mut all = Vec::new();
    while all.len() < most
        && let Some(more) = file.sound().ok()?
    {
        all.extend(more.samples);
    }
    all.truncate(most);
    Some(all.into())
}
