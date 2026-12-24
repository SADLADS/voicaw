//! A call or a voice channel: joining it through LiveKit, what we send to it and what comes from the others. In a
//! call the sound and pictures are encrypted with its key before they leave (as `client/src/voice/voiceClient.js`
//! has it), so the server only passes them on.
//!
//! All of it needs a Tokio runtime.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures::{FutureExt, StreamExt};
use livekit::e2ee::key_provider::{KeyDerivationAlgorithm, KeyProvider, KeyProviderOptions};
use livekit::e2ee::manager::E2eeManager;
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::options::{TrackPublishOptions, VideoCodec, VideoEncoding};
use livekit::track::{LocalAudioTrack, LocalTrack, LocalVideoTrack, RemoteTrack, TrackSource};
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use livekit::webrtc::prelude::{
    AudioFrame, AudioSourceOptions, I420Buffer, NV12Buffer, RtcAudioSource, RtcVideoSource,
    VideoFrame, VideoResolution, VideoRotation,
};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_stream::native::NativeVideoStream;
use livekit::{Room, RoomError, RoomEvent, RoomOptions};
use tokio::sync::mpsc::UnboundedReceiver;

/// Samples a second, of everything that's sent or comes.
pub const RATE: u32 = 48_000;
/// Samples in 10 ms.
pub const FRAME: usize = RATE as usize / 100;

#[derive(Debug)]
pub struct Error(RoomError);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Error {}

impl From<RoomError> for Error {
    fn from(error: RoomError) -> Self {
        Self(error)
    }
}

/// In the call until `leave`, or until this is dropped.
pub struct Call {
    room: Room,
}

/// What happens in it. Dropped, nobody's heard.
pub struct Events {
    events: UnboundedReceiver<RoomEvent>,
    /// If there's a key: everyone else has to have it too.
    encryption: Option<E2eeManager>,
}

pub enum Event {
    /// Someone's sound, to be played.
    Sound { from: String, sound: Sound },
    /// Someone's pictures.
    Pictures { from: String, pictures: Pictures },
    /// Someone sends without the call's key: the server, or someone it let in, playing at being them. Nothing of it
    /// is heard, and the call is to be left.
    NotEncrypted { from: String },
    /// It's over, or lost for good.
    Over,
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
        let (room, events) = Room::connect(address, token, options).await?;
        let encryption = key.map(|_| room.e2ee_manager().clone());
        Ok((Self { room }, Events { events, encryption }))
    }

    /// Starts sending a voice.
    pub async fn speak(&self) -> Result<Voice, Error> {
        // What's to be done to the sound (voicaw-sound) already is.
        let nothing = AudioSourceOptions {
            echo_cancellation: false,
            noise_suppression: false,
            auto_gain_control: false,
        };
        // No queue: it's sent as it comes.
        let source = NativeAudioSource::new(nothing, RATE, 1, 0);
        let track =
            LocalAudioTrack::create_audio_track("voice", RtcAudioSource::Native(source.clone()));
        let options = TrackPublishOptions {
            source: TrackSource::Microphone,
            dtx: true,
            red: true,
            ..Default::default()
        };
        self.room.local_participant().publish_track(LocalTrack::Audio(track), options).await?;
        Ok(Voice(source))
    }

    /// Starts sending a screen or window, of about this size.
    pub async fn show(&self, about: &Showing) -> Result<Screen, Error> {
        let size = VideoResolution { width: about.width, height: about.height };
        let source = NativeVideoSource::new(size, true);
        let track =
            LocalVideoTrack::create_video_track("screen", RtcVideoSource::Native(source.clone()));
        let options = TrackPublishOptions {
            source: TrackSource::Screenshare,
            video_codec: VideoCodec::VP8,
            video_encoding: Some(VideoEncoding {
                max_bitrate: about.bits_per_second,
                max_framerate: about.per_second.into(),
            }),
            ..Default::default()
        };
        self.room.local_participant().publish_track(LocalTrack::Video(track), options).await?;
        Ok(Screen(source))
    }

    pub async fn leave(self) -> Result<(), Error> {
        Ok(self.room.close().await?)
    }
}

impl Events {
    pub async fn next(&mut self) -> Event {
        loop {
            match self.events.recv().await {
                Some(RoomEvent::TrackSubscribed { track, publication, participant }) => {
                    let from = participant.identity().to_string();
                    if self.encryption.is_some()
                        && publication.encryption_type() == EncryptionType::None
                    {
                        return Event::NotEncrypted { from };
                    }
                    return match track {
                        RemoteTrack::Audio(track) => {
                            let sound = NativeAudioStream::new(track.rtc_track(), RATE as i32, 2);
                            let who = participant.identity();
                            let decrypted = self.encryption.as_ref().map(|encryption| {
                                // Always there. If it wasn't, silence is what's safe.
                                encryption.decrypted(who, publication.sid()).unwrap_or_default()
                            });
                            Event::Sound { from, sound: Sound { sound, decrypted, early: EARLY } }
                        }
                        RemoteTrack::Video(track) => {
                            let pictures = NativeVideoStream::new(track.rtc_track());
                            Event::Pictures { from, pictures: Pictures(pictures) }
                        }
                    };
                }
                Some(RoomEvent::Disconnected { .. }) | None => return Event::Over,
                Some(_) => {}
            }
        }
    }
}

/// Our voice.
pub struct Voice(NativeAudioSource);

impl Voice {
    /// The next 10 ms. Never waits.
    pub fn send(&self, frame: &[f32; FRAME]) {
        let data: Vec<i16> =
            frame.iter().map(|sample| (sample.clamp(-1., 1.) * 32767.).round() as i16).collect();
        let frame = AudioFrame {
            data: Cow::Owned(data),
            sample_rate: RATE,
            num_channels: 1,
            samples_per_channel: FRAME as u32,
        };
        // Without a queue it's done at once, and fails only for a frame of another length.
        let _ = self.0.capture_frame(&frame).now_or_never();
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Showing {
    pub width: u32,
    pub height: u32,
    pub per_second: u32,
    pub bits_per_second: u64,
}

/// What we share.
pub struct Screen(NativeVideoSource);

impl Screen {
    /// The next picture, as `voicaw-screen` gives them: rows of brightness, then of colour.
    pub fn send(&self, size: (u32, u32), brightness: (&[u8], usize), colour: (&[u8], usize)) {
        let (width, height) = size;
        let mut buffer = NV12Buffer::new(width, height);
        let (to_brightness, to_colour) = buffer.strides();
        let planes = buffer.data_mut();
        copy(brightness, (planes.0, to_brightness as usize), width as usize);
        copy(colour, (planes.1, to_colour as usize), width.next_multiple_of(2) as usize);
        self.0.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer));
    }
}

fn copy((from, from_row): (&[u8], usize), (to, to_row): (&mut [u8], usize), width: usize) {
    for (from, to) in from.chunks(from_row).zip(to.chunks_mut(to_row)) {
        to[..width].copy_from_slice(&from[..width]);
    }
}

/// Someone's sound.
pub struct Sound {
    sound: NativeAudioStream,
    /// In a call, whether any of it was decrypted yet. Packets that come before the decryption is ready are played as
    /// noise, and so is all that's sent with another key.
    decrypted: Option<Arc<AtomicBool>>,
    /// Frames still to be left out once some of it was.
    early: u32,
}

/// As long as such packets can wait to be played, before the first that was decrypted.
const EARLY: u32 = 20;

impl Sound {
    /// The next 10 ms, left and right by turns. None when it's over.
    pub async fn next(&mut self) -> Option<Cow<'static, [i16]>> {
        while let Some(decrypted) = &self.decrypted {
            if decrypted.load(Ordering::Acquire) {
                if self.early == 0 {
                    self.decrypted = None;
                    break;
                }
                self.early -= 1;
            }
            self.sound.next().await?;
        }
        Some(self.sound.next().await?.data)
    }
}

/// Someone's pictures. Those nobody takes in time are left out.
pub struct Pictures(NativeVideoStream);

impl Pictures {
    pub async fn next(&mut self) -> Option<I420Buffer> {
        Some(self.0.next().await?.buffer.to_i420())
    }
}
