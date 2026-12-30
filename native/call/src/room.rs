//! Who's in the call, what they send, and what of it we ask for.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use livekit::Room;
use livekit::e2ee::EncryptionType;
use livekit::id::TrackSid;
use livekit::participant::RemoteParticipant;
use livekit::publication::RemoteTrackPublication;
use livekit::track::{TrackDimension, TrackSource, VideoQuality};
use tokio::sync::oneshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    Voice,
    Camera,
    Screen,
    ScreenSound,
}

impl What {
    pub(crate) fn of(source: TrackSource) -> Option<Self> {
        match source {
            TrackSource::Microphone => Some(Self::Voice),
            TrackSource::Camera => Some(Self::Camera),
            TrackSource::Screenshare => Some(Self::Screen),
            TrackSource::ScreenshareAudio => Some(Self::ScreenSound),
            TrackSource::Unknown => None,
        }
    }
}

impl From<What> for TrackSource {
    fn from(what: What) -> Self {
        match what {
            What::Voice => Self::Microphone,
            What::Camera => Self::Camera,
            What::Screen => Self::Screenshare,
            What::ScreenSound => Self::ScreenshareAudio,
        }
    }
}

/// The largest of its sizes that's sent to us. The server sends a smaller one while there's no room for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Full,
    /// The smallest there is: half of a screen.
    Least,
    /// What's needed to fill this many pixels.
    Fill(u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camera {
    Off,
    /// It's back soon: a phone's, while its app isn't in front.
    Paused,
    On,
}

/// Somebody else in the call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    /// As the server gave it to them when they joined.
    pub name: String,
    pub is_muted: bool,
    pub camera: Camera,
    pub shares_screen: bool,
    /// Whose screen they watch, as the server says.
    pub watches: Option<String>,
}

impl Person {
    fn of(them: &RemoteParticipant) -> Self {
        let sent = |what| {
            let mut all = them.track_publications().into_values();
            all.find(|it| What::of(it.source()) == Some(what))
        };
        let id = them.identity().to_string();
        Self {
            name: them.name(),
            is_muted: sent(What::Voice).is_none_or(|it| it.is_muted()),
            camera: match sent(What::Camera) {
                None => Camera::Off,
                Some(it) if it.is_muted() => Camera::Paused,
                Some(_) => Camera::On,
            },
            shares_screen: sent(What::Screen).is_some(),
            watches: them.attributes().remove("watching").filter(|it| !it.is_empty() && *it != id),
            id,
        }
    }
}

/// What the server lets us send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowed {
    pub voice: bool,
    pub camera: bool,
    pub screen: bool,
}

#[derive(Default)]
struct Asked {
    wanted: HashMap<(String, What), Size>,
    /// What each of those that come was last asked to be.
    sizes: HashMap<TrackSid, Size>,
    /// Of everything that comes: dropped, it's over.
    coming: HashMap<TrackSid, oneshot::Sender<()>>,
}

pub(crate) struct Inside {
    pub(crate) room: Room,
    /// If there's a key: everyone else has to have it too.
    pub(crate) is_encrypted: bool,
    asked: Mutex<Asked>,
}

impl Inside {
    pub(crate) fn new(room: Room, is_encrypted: bool) -> Self {
        Self { room, is_encrypted, asked: Mutex::default() }
    }

    pub(crate) fn others(&self) -> Vec<Person> {
        let mut all: Vec<_> = self.room.remote_participants().into_values().collect();
        all.sort_by_cached_key(|it| (it.joined_at(), it.identity().to_string()));
        all.iter().map(Person::of).collect()
    }

    pub(crate) fn allowed(&self) -> Allowed {
        let Some(may) = self.room.local_participant().permission() else {
            return Allowed { voice: true, camera: false, screen: false };
        };
        // With none named it's all of them.
        // LiveKit's numbers for them. With none named it's all of them.
        let [camera, voice, screen] = [1, 2, 3].map(|source| {
            let named = &may.can_publish_sources;
            may.can_publish && (named.is_empty() || named.contains(&source))
        });
        Allowed { voice, camera, screen }
    }

    pub(crate) fn watch(&self, whom: &str, what: What, size: Option<Size>) {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        match size {
            Some(size) => asked.wanted.insert((whom.to_owned(), what), size),
            None => asked.wanted.remove(&(whom.to_owned(), what)),
        };
        drop(asked);
        // Who sends without the key is said with the next event: theirs has been, or is on its way.
        self.ask();
    }

    /// Something comes, until what's given says that it's over.
    pub(crate) fn comes(&self, sid: TrackSid) -> oneshot::Receiver<()> {
        let (coming, over) = oneshot::channel();
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).coming.insert(sid, coming);
        over
    }

    pub(crate) fn is_over(&self, sid: &TrackSid) {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).coming.remove(sid);
    }

    /// Asks the server for what we want of what there is, and for nothing else. Gives who sends without the call's key:
    /// nothing of that is ever asked for.
    pub(crate) fn ask(&self) -> Option<String> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        let Asked { wanted, sizes, coming } = &mut *asked;
        let mut without_key = None;
        for (id, them) in self.room.remote_participants() {
            for (sid, sent) in them.track_publications() {
                if self.is_encrypted && sent.encryption_type() == EncryptionType::None {
                    without_key = Some(id.to_string());
                    continue;
                }
                let size = match What::of(sent.source()) {
                    Some(What::Voice) => Some(Size::Full),
                    Some(what) => wanted.get(&(id.to_string(), what)).copied(),
                    None => None,
                };
                if sent.is_desired() != size.is_some() {
                    sent.set_subscribed(size.is_some());
                    sizes.remove(&sid);
                    coming.remove(&sid);
                }
                if let Some(size) = size
                    && sent.is_subscribed()
                    && sent.simulcasted()
                    && sizes.get(&sid) != Some(&size)
                {
                    resize(&sent, size);
                    sizes.insert(sid, size);
                }
            }
        }
        without_key
    }
}

fn resize(sent: &RemoteTrackPublication, size: Size) {
    match size {
        Size::Full => sent.set_video_quality(VideoQuality::High),
        Size::Least => sent.set_video_quality(VideoQuality::Low),
        Size::Fill(width, height) => sent.update_video_dimensions(TrackDimension(width, height)),
    }
}
