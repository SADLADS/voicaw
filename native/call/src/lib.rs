//! A call or a voice channel: joining it through LiveKit, what we send to it and what comes from the others. In a
//! call the sound and pictures are encrypted with its key before they leave (as `client/src/voice/voiceClient.js`
//! has it), so the server only passes them on.
//!
//! All of it needs a Tokio runtime.

mod drawn;
pub mod rejoin;
mod room;
mod speaking;

use std::borrow::Cow;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use futures::future::{Either, select};
use futures::stream::unfold;
use futures::{FutureExt, Stream, StreamExt};
use livekit::e2ee::key_provider::{KeyDerivationAlgorithm, KeyProvider, KeyProviderOptions};
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::options::{
    AudioEncoding, DegradationPreference, TrackPublishOptions, VideoCodec, VideoEncoding,
    VideoPreset,
};
use livekit::track::{LocalAudioTrack, LocalTrack, LocalVideoTrack, RemoteTrack};
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use livekit::webrtc::prelude::{
    AudioFrame, AudioSourceOptions, NV12Buffer, RtcAudioSource, RtcVideoSource, VideoFrame,
    VideoResolution, VideoRotation,
};
use livekit::webrtc::video_frame::native::VideoFrameBufferExt;
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_stream::native::NativeVideoStream;
use livekit::{DisconnectReason, Room, RoomError, RoomEvent, RoomOptions};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;
use tokio::time::timeout;

pub use drawn::{Drawn, Space};
/// A picture, and for its size.
pub use livekit::webrtc::prelude::{I420Buffer, VideoBuffer};
pub use room::{Allowed, Camera, Person, Size, What};
pub use speaking::Speaking;

use room::Inside;

/// Samples a second, of everything that's sent or comes.
pub const RATE: u32 = 48_000;
/// Samples in 10 ms.
pub const FRAME: usize = RATE as usize / 100;
/// The longest that joining may take.
const JOINING: Duration = Duration::from_secs(20);

#[derive(Debug)]
pub enum Error {
    LiveKit(RoomError),
    TookTooLong,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LiveKit(error) => error.fmt(f),
            Self::TookTooLong => f.write_str("joining took too long"),
        }
    }
}

impl std::error::Error for Error {}

impl From<RoomError> for Error {
    fn from(error: RoomError) -> Self {
        Self::LiveKit(error)
    }
}

/// In the call until `leave`, or until this is dropped.
pub struct Call(Arc<Inside>);

/// What happens in it. It's to be taken as it comes: only then is what's new asked for.
pub struct Events {
    events: UnboundedReceiver<RoomEvent>,
    inside: Weak<Inside>,
    /// Everyone's gone and comes back meanwhile.
    is_reconnecting: bool,
}

pub enum Event {
    /// Somebody came. After this, `Left`, `Reconnected` and `Changed`, `Call::others` and `Call::allowed` may say
    /// something else.
    Joined,
    Left,
    /// What somebody sends or is called, whose screen they watch, or what we may do.
    Changed,
    /// Someone's sound, to be played: `What::Voice` or `What::ScreenSound`.
    Sound {
        from: String,
        what: What,
        sound: Sound,
    },
    /// Someone's pictures: `What::Camera` or `What::Screen`.
    Pictures {
        from: String,
        what: What,
        pictures: Pictures,
    },
    /// Someone sends without the call's key: the server, or someone it let in, playing at being them. Nothing of it
    /// is heard, and the call is to be left.
    NotEncrypted {
        from: String,
    },
    /// It's lost, and LiveKit tries to get it back.
    Reconnecting,
    Reconnected,
    /// It's over, or lost for good.
    Over(Ended),
}

/// Why it's over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// We left.
    Left,
    /// The same person joined with something else.
    Elsewhere,
    /// Somebody, or the server, took us out.
    Removed,
    /// There's no such call any more.
    Closed,
    /// Nobody meant it to be: a voice channel is joined again (`rejoin`).
    Lost,
}

impl From<DisconnectReason> for Ended {
    fn from(reason: DisconnectReason) -> Self {
        match reason {
            DisconnectReason::ClientInitiated => Self::Left,
            DisconnectReason::DuplicateIdentity => Self::Elsewhere,
            DisconnectReason::ParticipantRemoved => Self::Removed,
            DisconnectReason::RoomDeleted | DisconnectReason::RoomClosed => Self::Closed,
            _ => Self::Lost,
        }
    }
}

impl Call {
    /// `address` and `token` are what the API gives. `key` is the call's; a guild's voice
    /// channel has none.
    pub async fn join(
        address: &str,
        token: &str,
        key: Option<&[u8; 32]>,
    ) -> Result<(Self, Events), Error> {
        // As the JavaScript library does with a key that's bytes.
        let how = KeyProviderOptions {
            key_derivation_algorithm: KeyDerivationAlgorithm::HKDF,
            ..Default::default()
        };
        let encryption = key.map(|key| E2eeOptions {
            encryption_type: EncryptionType::Gcm,
            key_provider: KeyProvider::with_shared_key(how, key.to_vec()),
        });
        let mut options = RoomOptions::default();
        options.encryption = encryption;
        // What comes is asked for: see `Inside::ask`.
        options.auto_subscribe = false;
        let joined = timeout(JOINING, Room::connect(address, token, options)).await;
        let (room, events) = joined.map_err(|_| Error::TookTooLong)??;
        let inside = Arc::new(Inside::new(room, key.is_some()));
        let events = Events { events, inside: Arc::downgrade(&inside), is_reconnecting: false };
        Ok((Self(inside), events))
    }

    /// Who we are in it.
    pub fn own_id(&self) -> String {
        self.0.room.local_participant().identity().to_string()
    }

    /// Another one once it was lost and had to be joined anew: the server doesn't know what it knew then.
    pub fn session(&self) -> String {
        self.0.room.local_participant().sid().to_string()
    }

    pub fn allowed(&self) -> Allowed {
        self.0.allowed()
    }

    /// Everyone else, those who came first before the others.
    pub fn others(&self) -> Vec<Person> {
        self.0.others()
    }

    /// Asks for somebody's camera, or their screen or its sound, at that size; with None it's no longer sent to us.
    /// Voices always come. It's remembered, whether they send it now or later.
    pub fn watch(&self, whom: &str, what: What, size: Option<Size>) {
        self.0.watch(whom, what, size);
    }

    /// Starts sending a voice.
    pub async fn speak(&self, bits_per_second: u64) -> Result<Voice, Error> {
        let source = untouched(1);
        let track = self.play(What::Voice, &source, bits_per_second).await?;
        Ok(Voice {
            source,
            track,
            inside: Arc::downgrade(&self.0),
            is_muted: AtomicBool::new(false),
        })
    }

    /// Starts sending what's heard with our screen.
    pub async fn share_sound(
        &self,
        sound: &ScreenSound,
        bits_per_second: u64,
    ) -> Result<(), Error> {
        self.play(What::ScreenSound, &sound.source, bits_per_second).await.map(drop)
    }

    async fn play(
        &self,
        what: What,
        source: &NativeAudioSource,
        bits_per_second: u64,
    ) -> Result<LocalAudioTrack, Error> {
        let name = if what == What::ScreenSound { "screen sound" } else { "voice" };
        let track =
            LocalAudioTrack::create_audio_track(name, RtcAudioSource::Native(source.clone()));
        let options = TrackPublishOptions {
            source: what.into(),
            audio_encoding: Some(AudioEncoding { max_bitrate: bits_per_second }),
            dtx: true,
            red: true,
            ..Default::default()
        };
        let to = self.0.room.local_participant();
        to.publish_track(LocalTrack::Audio(track.clone()), options).await?;
        Ok(track)
    }

    /// Starts sending a screen or window, of about this size.
    pub async fn show_screen(&self, about: &Showing) -> Result<Shown, Error> {
        // The half-size one that LiveKit adds by itself has 3 pictures a second.
        let half = VideoPreset::new(
            about.width / 2,
            about.height / 2,
            (about.bits_per_second / 4).max(150_000),
            about.per_second.into(),
        );
        self.show(What::Screen, about, vec![half]).await
    }

    /// Starts sending a camera, in three sizes.
    pub async fn show_camera(&self, about: &Showing) -> Result<Shown, Error> {
        let smaller = vec![
            VideoPreset::new(320, 180, 160_000, 20.),
            VideoPreset::new(640, 360, 450_000, 20.),
        ];
        self.show(What::Camera, about, smaller).await
    }

    async fn show(
        &self,
        what: What,
        about: &Showing,
        smaller: Vec<VideoPreset>,
    ) -> Result<Shown, Error> {
        // 15 a second are for reading: it stays sharp when there's little room, and the others smooth.
        let is_for_reading = what == What::Screen && about.per_second <= 15;
        let size = VideoResolution { width: about.width, height: about.height };
        let source = NativeVideoSource::new(size, is_for_reading);
        let name = if what == What::Screen { "screen" } else { "camera" };
        let track =
            LocalVideoTrack::create_video_track(name, RtcVideoSource::Native(source.clone()));
        let options = TrackPublishOptions {
            source: what.into(),
            video_codec: VideoCodec::VP8,
            video_encoding: Some(VideoEncoding {
                max_bitrate: about.bits_per_second,
                max_framerate: about.per_second.into(),
            }),
            simulcast_layers: Some(smaller),
            degradation_preference: Some(if is_for_reading {
                DegradationPreference::MaintainResolution
            } else {
                DegradationPreference::MaintainFramerate
            }),
            ..Default::default()
        };
        self.0.room.local_participant().publish_track(LocalTrack::Video(track), options).await?;
        Ok(Shown(source))
    }

    /// Stops sending it.
    pub async fn stop(&self, what: What) -> Result<(), Error> {
        let us = self.0.room.local_participant();
        for (sid, sent) in us.track_publications() {
            if What::of(sent.source()) == Some(what) {
                us.unpublish_track(&sid).await?;
            }
        }
        Ok(())
    }

    pub async fn leave(self) -> Result<(), Error> {
        Ok(self.0.room.close().await?)
    }
}

impl Events {
    pub async fn next(&mut self) -> Event {
        loop {
            let event = self.events.recv().await;
            let Some(inside) = self.inside.upgrade() else { return Event::Over(Ended::Left) };
            let event = match event {
                None => return Event::Over(Ended::Lost),
                Some(RoomEvent::Disconnected { reason }) => return Event::Over(reason.into()),
                Some(event) => event,
            };
            if let Some(from) = inside.ask() {
                return Event::NotEncrypted { from };
            }
            return match event {
                RoomEvent::TrackSubscribed { track, publication, participant } => {
                    let from = participant.identity().to_string();
                    if inside.is_encrypted && publication.encryption_type() == EncryptionType::None
                    {
                        return Event::NotEncrypted { from };
                    }
                    let Some(what) = What::of(publication.source()) else { continue };
                    let over = inside.comes(publication.sid());
                    match track {
                        RemoteTrack::Audio(track) => {
                            let sound = NativeAudioStream::new(track.rtc_track(), RATE as i32, 2);
                            Event::Sound { from, what, sound: Sound(Coming::new(sound, over)) }
                        }
                        RemoteTrack::Video(track) => {
                            let pictures = NativeVideoStream::new(track.rtc_track());
                            Event::Pictures {
                                from,
                                what,
                                pictures: Pictures(Coming::new(pictures, over)),
                            }
                        }
                    }
                }
                // LiveKit's streams only fall silent.
                RoomEvent::TrackUnsubscribed { publication, .. } => {
                    inside.is_over(&publication.sid());
                    continue;
                }
                RoomEvent::Reconnecting => {
                    self.is_reconnecting = true;
                    Event::Reconnecting
                }
                RoomEvent::Reconnected => {
                    self.is_reconnecting = false;
                    Event::Reconnected
                }
                RoomEvent::ParticipantConnected(_) if !self.is_reconnecting => Event::Joined,
                RoomEvent::ParticipantDisconnected(_) if !self.is_reconnecting => Event::Left,
                RoomEvent::TrackPublished { .. }
                | RoomEvent::TrackUnpublished { .. }
                | RoomEvent::TrackMuted { .. }
                | RoomEvent::TrackUnmuted { .. }
                | RoomEvent::ParticipantNameChanged { .. }
                | RoomEvent::ParticipantAttributesChanged { .. }
                | RoomEvent::ParticipantPermissionChanged { .. } => Event::Changed,
                _ => continue,
            };
        }
    }
}

/// What's to be done to the sound (voicaw-sound) already is.
fn untouched(channels: u32) -> NativeAudioSource {
    let nothing = AudioSourceOptions {
        echo_cancellation: false,
        noise_suppression: false,
        auto_gain_control: false,
    };
    // No queue: it's sent as it comes.
    NativeAudioSource::new(nothing, RATE, channels, 0)
}

/// Never waits.
fn send(source: &NativeAudioSource, samples: &[f32]) {
    let data: Vec<i16> =
        samples.iter().map(|sample| (sample.clamp(-1., 1.) * 32767.).round() as i16).collect();
    let frame = AudioFrame {
        num_channels: (data.len() / FRAME) as u32,
        data: Cow::Owned(data),
        sample_rate: RATE,
        samples_per_channel: FRAME as u32,
    };
    // Without a queue it's done at once, and fails only for a frame of another length.
    let _ = source.capture_frame(&frame).now_or_never();
}

/// What's heard with our screen, left and right. Nobody hears it before `Call::share_sound`.
#[derive(Clone)]
pub struct ScreenSound {
    source: NativeAudioSource,
    /// What's left for the next 10 ms.
    rest: Vec<[f32; 2]>,
}

impl Default for ScreenSound {
    fn default() -> Self {
        Self { source: untouched(2), rest: Vec::new() }
    }
}

impl ScreenSound {
    /// What comes next, as much as there is. Never waits.
    pub fn send(&mut self, samples: &[[f32; 2]]) {
        self.rest.extend_from_slice(samples);
        let (frames, rest) = self.rest.as_chunks::<FRAME>();
        for frame in frames {
            send(&self.source, frame.as_flattened());
        }
        let sent = self.rest.len() - rest.len();
        self.rest.drain(..sent);
    }
}

/// Our voice.
pub struct Voice {
    source: NativeAudioSource,
    track: LocalAudioTrack,
    inside: Weak<Inside>,
    is_muted: AtomicBool,
}

impl Voice {
    /// The next 10 ms. Never waits. Muted, nothing's sent.
    pub fn send(&self, frame: &[f32; FRAME]) {
        if self.is_muted.load(Ordering::Relaxed) {
            return;
        }
        send(&self.source, frame);
    }

    /// The others are told. It stays so when the call is lost and comes back.
    pub fn mute(&self, is_muted: bool) {
        self.is_muted.store(is_muted, Ordering::Relaxed);
        // In between, when it's sent anew after the call was lost, there's only the track: LiveKit goes by that then.
        if is_muted {
            self.track.mute();
        } else {
            self.track.unmute();
        }
        let Some(inside) = self.inside.upgrade() else { return };
        for sent in inside.room.local_participant().track_publications().into_values() {
            if What::of(sent.source()) == Some(What::Voice) {
                if is_muted {
                    sent.mute();
                } else {
                    sent.unmute();
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Showing {
    pub width: u32,
    pub height: u32,
    pub per_second: u32,
    pub bits_per_second: u64,
}

impl Showing {
    /// Today's app has cameras like this.
    pub const CAMERA: Self =
        Self { width: 1280, height: 720, per_second: 30, bits_per_second: 1_700_000 };
}

/// Our screen or camera, sent until `Call::stop`.
pub struct Shown(NativeVideoSource);

impl Shown {
    /// The next picture, as `voicaw-screen` gives them: rows of brightness, then of colour.
    pub fn send(&self, size: (u32, u32), brightness: (&[u8], usize), colour: (&[u8], usize)) {
        let buffer = buffer(size, brightness, colour);
        self.0.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer));
    }

    /// The next picture, which is given back.
    pub fn show(&self, picture: I420Buffer) -> I420Buffer {
        let frame = VideoFrame::new(VideoRotation::VideoRotation0, picture);
        self.0.capture_frame(&frame);
        frame.buffer
    }
}

/// One of our own, from rows of brightness and of colour: no larger than `most`, and as wide as that makes it.
pub fn picture(
    size: (u32, u32),
    brightness: (&[u8], usize),
    colour: (&[u8], usize),
    most: (u32, u32),
) -> I420Buffer {
    let mut whole = buffer(size, brightness, colour);
    let (width, height) = Space { width: most.0, height: most.1, is_filled: false }.fits(size);
    // Colour is for each two pixels.
    let fits = (width.next_multiple_of(2), height.next_multiple_of(2));
    if fits == size { whole.to_i420() } else { whole.scale(fits.0 as i32, fits.1 as i32).to_i420() }
}

fn buffer(size: (u32, u32), brightness: (&[u8], usize), colour: (&[u8], usize)) -> NV12Buffer {
    let (width, height) = size;
    let mut buffer = NV12Buffer::new(width, height);
    let (to_brightness, to_colour) = buffer.strides();
    let planes = buffer.data_mut();
    copy(brightness, (planes.0, to_brightness as usize), width as usize);
    copy(colour, (planes.1, to_colour as usize), width.next_multiple_of(2) as usize);
    buffer
}

fn copy((from, from_row): (&[u8], usize), (to, to_row): (&mut [u8], usize), width: usize) {
    for (from, to) in from.chunks(from_row).zip(to.chunks_mut(to_row)) {
        to[..width].copy_from_slice(&from[..width]);
    }
}

/// What comes, until it's no longer asked for or sent.
struct Coming<S> {
    stream: S,
    /// None once it's over.
    over: Option<oneshot::Receiver<()>>,
}

impl<S: Stream + Unpin> Coming<S> {
    fn new(stream: S, over: oneshot::Receiver<()>) -> Self {
        Self { stream, over: Some(over) }
    }

    async fn next(&mut self) -> Option<S::Item> {
        let next = match select(self.over.as_mut()?, self.stream.next()).await {
            Either::Left(_) => None,
            Either::Right((next, _)) => next,
        };
        if next.is_none() {
            self.over = None;
        }
        next
    }
}

/// Someone's sound.
pub struct Sound(Coming<NativeAudioStream>);

impl Sound {
    /// The next 10 ms, left and right by turns. None when it's over. Silent if it's sent with another key.
    pub async fn next(&mut self) -> Option<Cow<'static, [i16]>> {
        Some(self.0.next().await?.data)
    }
}

/// Someone's pictures. Those nobody takes in time are left out.
pub struct Pictures(Coming<NativeVideoStream>);

impl Pictures {
    /// The same, one after the other.
    pub fn stream(self) -> impl Stream<Item = I420Buffer> + Send + Unpin {
        Box::pin(unfold(self, async |mut from| Some((from.next().await?, from))))
    }

    /// None when it's over.
    pub async fn next(&mut self) -> Option<I420Buffer> {
        Some(self.0.next().await?.buffer.to_i420())
    }
}
