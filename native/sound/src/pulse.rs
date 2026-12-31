//! PulseAudio, and PipeWire which answers to it too: nearly every Linux desktop. It resamples for us,
//! and moves what's playing when the default device changes or one is unplugged.

use std::ffi::{CStr, CString};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;
use std::{env, fs, thread};

use futures_executor::block_on;
use pulseaudio::protocol::stream::{BufferAttr, StreamFlags};
use pulseaudio::protocol::{
    ChannelMap, ChannelPosition, PlaybackStreamParams, Prop, Props, PulseError, RecordStreamParams,
    SampleFormat, SampleSpec,
};
use pulseaudio::{AsPlaybackSource, Client, ClientError, PlaybackStream, RecordStream};

use crate::devices::{Device, Devices, Error, Hear, Host, Play, Stream};
use crate::others::{Heard, Program, Programs, listen};
use crate::shared::HearOthers;
use crate::{FRAME, RATE};

/// What the system's volume control calls us.
const NAME: &str = "Voicaw";

/// Bytes in a sample; for the speakers there are two at a time.
const SAMPLE: usize = size_of::<f32>();
const FRAME_BYTES: u32 = (FRAME * SAMPLE) as u32;

/// How many have been played. Those with the same number would start and stop together: PulseAudio refuses one that's begun
/// while another already plays.
static STREAMS: AtomicU32 = AtomicU32::new(0);

pub(crate) struct Pulse(Client);

impl From<ClientError> for Error {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::ServerError(PulseError::NoEntity) => Self::NoDevice,
            ClientError::ServerError(PulseError::AccessDenied) => Self::NotAllowed,
            ClientError::ServerError(PulseError::Busy) => Self::Busy,
            error => Self::Other(error.into()),
        }
    }
}

impl Pulse {
    /// None if there isn't one.
    pub(crate) fn connect() -> Option<Self> {
        let socket = UnixStream::connect(pulseaudio::socket_path_from_env()?).ok()?;
        Client::new_unix(CString::new(NAME).ok()?, socket, Some(cookie())).ok().map(Self)
    }
}

/// What proves to PulseAudio that we're this user. Where it isn't found, zeros, as PulseAudio's own library
/// does: it's not always looked at, but one of another length is always refused.
fn cookie() -> Vec<u8> {
    const LENGTH: usize = 256;
    let configured =
        env::var_os("XDG_CONFIG_HOME").map(|config| PathBuf::from(config).join("pulse/cookie"));
    let read = |path: PathBuf| fs::read(path).ok().filter(|cookie| cookie.len() == LENGTH);
    let theirs = || pulseaudio::cookie_path_from_env().and_then(read);
    match env::var_os("PULSE_COOKIE") {
        Some(_) => theirs(),
        None => configured.and_then(read).or_else(theirs),
    }
    .unwrap_or_else(|| vec![0; LENGTH])
}

/// The chosen device, if it's still there.
fn chosen<'a>(
    device: Option<&str>,
    mut there: impl Iterator<Item = &'a CString>,
) -> Option<CString> {
    let device = device?;
    there.find(|name| name.as_bytes() == device.as_bytes()).cloned()
}

fn spec(channels: u8) -> SampleSpec {
    SampleSpec { format: SampleFormat::Float32Le, sample_rate: RATE, channels }
}

fn properties() -> Props {
    let mut properties = Props::new();
    if let Ok(name) = CString::new(NAME) {
        properties.set(Prop::MediaName, name);
    }
    properties
}

/// With this it sets the device itself up for the delay that's asked for.
fn flags() -> StreamFlags {
    StreamFlags { adjust_latency: true, ..Default::default() }
}

impl Host for Pulse {
    fn devices(&self) -> Result<Devices, Error> {
        let named = |name: &CString, description: Option<&CString>| Device {
            id: name.to_string_lossy().into_owned(),
            name: description.unwrap_or(name).to_string_lossy().into_owned(),
        };
        let (server, sources, sinks) = block_on(async {
            Ok::<_, ClientError>((
                self.0.server_info().await?,
                self.0.list_sources().await?,
                self.0.list_sinks().await?,
            ))
        })?;
        // Every pair of speakers can also be listened to, which isn't a microphone.
        let sources = sources.iter().filter(|source| source.monitor_of_sink_index.is_none());
        let microphones: Vec<_> =
            sources.map(|source| named(&source.name, source.description.as_ref())).collect();
        let speakers: Vec<_> =
            sinks.iter().map(|sink| named(&sink.name, sink.description.as_ref())).collect();
        let default = |of: &[Device], name: Option<CString>| {
            let name = name?;
            of.iter()
                .find(|device| device.id.as_bytes() == name.as_bytes())
                .map(|device| device.name.clone())
        };
        Ok(Devices {
            default_microphone: default(&microphones, server.default_source_name),
            default_speakers: default(&speakers, server.default_sink_name),
            microphones,
            speakers,
        })
    }

    fn hear(&self, device: Option<&str>, mut hear: Hear) -> Result<Stream, Error> {
        let sources = block_on(self.0.list_sources())?;
        let mut microphones =
            sources.iter().filter(|source| source.monitor_of_sink_index.is_none()).peekable();
        // Asked for a default one it doesn't have, the server gives what the speakers are playing.
        microphones.peek().ok_or(Error::NoDevice)?;
        let source_name = chosen(device, microphones.map(|source| &source.name));
        let mut samples = Vec::new();
        // On a connection of its own: PipeWire holds a microphone's sound back, for seconds at times, while
        // anything else is waiting to be sent on the same one, as what the speakers ask for always is.
        let connection = Self::connect().ok_or(Error::NoDevice)?;
        let stream = block_on(connection.0.create_record_stream(
            RecordStreamParams {
                sample_spec: spec(1),
                channel_map: ChannelMap::new([ChannelPosition::Mono]),
                source_name,
                buffer_attr: BufferAttr { fragment_size: FRAME_BYTES, ..Default::default() },
                flags: flags(),
                props: properties(),
                ..Default::default()
            },
            move |bytes: &[u8]| {
                samples.clear();
                samples
                    .extend(bytes.as_chunks().0.iter().map(|sample| f32::from_le_bytes(*sample)));
                hear(&samples);
            },
        ))?;
        Ok(Box::new(stream))
    }

    fn play(&self, device: Option<&str>, mut play: Play) -> Result<Stream, Error> {
        let sinks = block_on(self.0.list_sinks())?;
        let sink_name = chosen(device, sinks.iter().map(|sink| &sink.name));
        let mut samples = Vec::new();
        // In millionths of a second.
        let delay = Arc::new(AtomicU64::new(u64::from(PLAYED_AHEAD) * 10_000));
        let now = delay.clone();
        let source = move |bytes: &mut [u8]| {
            let (wanted, _) = bytes.as_chunks_mut::<SAMPLE>();
            samples.clear();
            samples.resize(wanted.len() / 2, [0.; 2]);
            play(&mut samples, Duration::from_micros(now.load(Ordering::Relaxed)));
            for (bytes, sample) in wanted.iter_mut().zip(samples.as_flattened()) {
                *bytes = sample.to_le_bytes();
            }
            samples.len() * 2 * SAMPLE
        };
        let stream = block_on(self.0.create_playback_stream(
            PlaybackStreamParams {
                sync_id: STREAMS.fetch_add(1, Ordering::Relaxed),
                sample_spec: spec(2),
                channel_map: ChannelMap::new([
                    ChannelPosition::FrontLeft,
                    ChannelPosition::FrontRight,
                ]),
                sink_name,
                buffer_attr: BufferAttr {
                    target_length: 2 * PLAYED_AHEAD * FRAME_BYTES,
                    minimum_request_length: 2 * FRAME_BYTES,
                    ..Default::default()
                },
                flags: flags(),
                props: properties(),
                ..Default::default()
            },
            source.as_playback_source(),
        ))?;
        Ok(Box::new(Playing::new(stream, delay)))
    }

    fn is_there(&self) -> bool {
        block_on(self.0.server_info()).is_ok()
    }
}

/// What's playing, asked now and then how long its sound takes: it changes when it's moved to other speakers.
struct Playing {
    _stream: PlaybackStream,
    /// Ends the asking when it's dropped.
    _asking: Sender<()>,
}

const ASKED_EVERY: Duration = Duration::from_secs(1);

impl Playing {
    fn new(stream: PlaybackStream, delay: Arc<AtomicU64>) -> Self {
        let (asking, over) = channel();
        let asked = stream.clone();
        let ask = move || {
            while let Ok(about) = block_on(asked.timing_info()) {
                let waiting = (about.write_offset - about.read_offset).max(0) as u64;
                let waiting = waiting * 1_000_000 / (u64::from(RATE) * 2 * SAMPLE as u64);
                delay.store(about.sink_usec + waiting, Ordering::Relaxed);
                if over.recv_timeout(ASKED_EVERY) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
            }
        };
        // Without it the delay's a guess, which is no reason not to play.
        let _ = thread::Builder::new().name("sound's delay".into()).spawn(ask);
        Self { _stream: stream, _asking: asking }
    }
}

/// Frames given to the speakers before they're heard: fewer is a shorter delay, too few is gaps when the
/// computer's busy.
const PLAYED_AHEAD: u32 = 3;

/// What other programs play. On a connection of its own, as the microphone.
pub(crate) fn hear_others(hear: HearOthers) -> Result<Stream, Error> {
    let connection = Pulse::connect().ok_or(Error::NoDevice)?;
    Ok(Box::new(listen(connection, hear)?))
}

impl Programs for Pulse {
    type Recording = RecordStream;

    fn there(&self) -> Result<Vec<Program>, Error> {
        let there = block_on(self.0.list_sink_inputs())?.into_iter().map(|it| {
            let process = it.props.get(Prop::ApplicationProcessId);
            let process = process.and_then(|id| CStr::from_bytes_until_nul(id).ok());
            Program {
                number: it.index,
                process: process.and_then(|id| id.to_str().ok()?.parse().ok()),
                // PulseAudio's modules are nobody's, and PipeWire's say which other end they have.
                passes_on: it.client_index.is_none()
                    || it.props.get_bytes(c"node.link-group").is_some(),
            }
        });
        Ok(there.collect())
    }

    fn record(&self, number: u32, mut heard: Heard) -> Result<RecordStream, Error> {
        let stream = block_on(self.0.create_record_stream(
            RecordStreamParams {
                sample_spec: spec(2),
                channel_map: ChannelMap::new([
                    ChannelPosition::FrontLeft,
                    ChannelPosition::FrontRight,
                ]),
                direct_on_input_index: Some(number),
                buffer_attr: BufferAttr { fragment_size: 2 * FRAME_BYTES, ..Default::default() },
                flags: flags(),
                props: properties(),
                ..Default::default()
            },
            move |bytes: &[u8]| {
                let (samples, _) = bytes.as_chunks::<SAMPLE>();
                let samples = samples.as_chunks::<2>().0.iter();
                heard.next(samples.map(|both| both.map(f32::from_le_bytes)));
            },
        ))?;
        Ok(stream)
    }
}
