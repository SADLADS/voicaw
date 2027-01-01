//! Sending a file: encrypted here, then put where the server says, a big one in parts so that it's never in memory
//! whole (`client/src/services/attachmentUpload.js`).

use std::convert::Infallible;
use std::fs::File;
use std::io::{self, Cursor, SeekFrom};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime};

use bytes::Bytes;
use futures::{StreamExt, TryStreamExt, stream};
use http_body::{Frame, SizeHint};
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, redirect};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::watch;
use tokio::time::sleep;
use url::Url;

use super::{Address, PIECE, Sealer, Stream, TAG};
use crate::server::{Failure, Server, Stops, heavy, is_safe, network};

const CONNECT: Duration = Duration::from_secs(10);
/// One that hasn't moved for so long isn't going to. What the system took of it may still be on its way for a while.
const STILL: Duration = Duration::from_secs(120);
/// Up to this much goes in one request.
const MOST_AT_ONCE: u64 = 16 * 1024 * 1024;
const PARTS_AT_ONCE: usize = 3;
const TRIES: u32 = 3;
/// Of what's given to the network at a time, which is how finely it's told how far it is.
const STEP: usize = 64 * 1024;
/// All the server ever hears of what's in it.
const KIND: &str = "application/octet-stream";

#[derive(Clone, Debug, PartialEq)]
pub enum NotSent {
    Server(Failure),
    /// Where the files are kept didn't take it: how it answered, if it did.
    Store(Option<u16>),
    /// It can't be read, or isn't what it was when it was picked.
    File,
}

/// The largest file that may be sent, where encrypted ones may have this many bytes.
pub fn largest_file(most_stored: u64) -> u64 {
    most_stored / (PIECE + TAG) * PIECE
}

/// What's to be sent, on this device.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    place: Place,
    size: u64,
}

#[derive(Clone, PartialEq)]
enum Place {
    Memory(Arc<[u8]>),
    Disk { path: PathBuf, changed: Option<SystemTime> },
}

impl std::fmt::Debug for Place {
    /// Without what's in it, or what it's called.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Memory(_) => "Memory",
            Self::Disk { .. } => "Disk",
        })
    }
}

impl Source {
    /// It has to stay as it is until it's sent.
    pub fn file(path: PathBuf) -> io::Result<Self> {
        let about = path.metadata()?;
        if !about.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let place = Place::Disk { path, changed: about.modified().ok() };
        Ok(Self { place, size: about.len() })
    }

    pub fn memory(bytes: impl Into<Arc<[u8]>>) -> Self {
        let bytes = bytes.into();
        Self { size: bytes.len() as u64, place: Place::Memory(bytes) }
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// To be read. An error if it isn't what it was.
    pub fn open(&self) -> io::Result<Box<dyn Stream>> {
        match &self.place {
            Place::Memory(bytes) => Ok(Box::new(Cursor::new(bytes.clone()))),
            Place::Disk { path, changed } => {
                let file = File::open(path)?;
                let about = file.metadata()?;
                // Half of the one and half of the other would be neither.
                if about.len() != self.size || about.modified().ok() != *changed {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                Ok(Box::new(file))
            }
        }
    }

    /// These of its pieces, encrypted. It reads the disk.
    fn sealed(&self, sealer: &Sealer, first: u64, count: u64) -> io::Result<Bytes> {
        let mut file = self.open()?;
        file.seek(SeekFrom::Start(first * PIECE))?;
        let mut stored =
            Vec::with_capacity((count * (PIECE + TAG)).min(sealer.stored_size()) as usize);
        (first..first + count).try_for_each(|piece| sealer.seal(piece, &mut file, &mut stored))?;
        Ok(stored.into())
    }
}

/// What's found out about a file before it's sent. Nothing, if it can't be read: it's sent all the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    /// Width and height of a picture or video.
    pub shape: Option<(u32, u32)>,
    /// Of a video or a voice message, in seconds.
    pub length: Option<f64>,
    /// Of a PDF.
    pub pages: Option<u32>,
    /// A smaller picture of it, as a file.
    pub small: Option<Arc<[u8]>>,
    /// It's a voice message, this loud.
    pub voice: Option<Vec<u8>>,
}

/// A file to send, and what's known of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Outgoing {
    pub source: Source,
    /// Its type, as whoever opens it hears it.
    pub kind: String,
    /// Width and height of a picture or video.
    pub shape: Option<(u32, u32)>,
    /// Of a video or sound, in seconds.
    pub length: Option<f64>,
    /// Of a PDF.
    pub pages: Option<u32>,
    /// It's a voice message, this loud.
    pub voice: Option<Vec<u8>>,
    pub is_spoiler: bool,
    /// A smaller picture of it: a file of its own.
    pub small: Option<Arc<[u8]>>,
}

impl Outgoing {
    /// How many bytes there are to send.
    pub fn stored_size(&self) -> u64 {
        self.source.size + self.source.size.div_ceil(PIECE).max(1) * TAG
    }

    /// Its address, for the message. `told`: how many bytes have gone; after a part that failed it's fewer again.
    /// It stops when nobody waits any more.
    pub async fn send(self, server: &Server, told: watch::Sender<u64>) -> Result<String, NotSent> {
        let server = server.clone();
        let mut work = Stops(network().spawn(async move { self.upload(&server, told).await }));
        (&mut work.0).await.unwrap_or(Err(NotSent::Store(None)))
    }

    async fn upload(self, server: &Server, told: watch::Sender<u64>) -> Result<String, NotSent> {
        let sealer = Arc::new(Sealer::new(self.source.size).ok_or(NotSent::File)?);
        let small = match &self.small {
            Some(small) => {
                let sealed = sealer.seal_poster(small).into();
                Some(put_whole(server, sealed, &Arc::new(Count::new(1, None))).await?)
            }
            None => None,
        };
        let url = if sealer.stored_size() <= MOST_AT_ONCE {
            let sealed = seal(&self.source, &sealer, 0, sealer.pieces()).await?;
            put_whole(server, sealed, &Arc::new(Count::new(1, Some(told)))).await?
        } else {
            put_in_parts(server, &self.source, &sealer, told).await?
        };
        let address = Address {
            url,
            key: sealer.key(),
            is_plain: false,
            nonce: Some(sealer.nonce()),
            kind: self.kind,
            size: Some(self.source.size),
            shape: self.shape.filter(|(width, height)| *width > 0 && *height > 0),
            is_spoiler: self.is_spoiler,
            poster: small,
            pages: self.pages,
            length: self.length.filter(|length| *length > 0.),
            voice: self.voice.map(Some),
            here: None,
        };
        Ok(address.written())
    }
}

async fn seal(
    source: &Source,
    sealer: &Arc<Sealer>,
    first: u64,
    count: u64,
) -> Result<Bytes, NotSent> {
    let (source, sealer) = (source.clone(), sealer.clone());
    heavy(move || source.sealed(&sealer, first, count)).await.map_err(|_| NotSent::File)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Room {
    upload_url: String,
    file_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoomInParts {
    name: String,
    file_url: String,
    part_size: u64,
    part_count: u64,
}

#[derive(Deserialize)]
struct RoomForPart {
    url: String,
}

/// In one request. Gives where it is.
async fn put_whole(server: &Server, sealed: Bytes, count: &Arc<Count>) -> Result<String, NotSent> {
    // Its size is signed into the address it gets: no other is taken.
    let ask = server.get(format!("upload_file?type={KIND}&size={}", sealed.len()));
    let room: Room = ask.send().await.map_err(NotSent::Server)?;
    put(&room.upload_url, sealed, Some(KIND), count, 0).await?;
    Ok(room.file_url)
}

/// On the server until it's whole. Without an end it's to be forgotten there, whatever the reason.
struct Unfinished {
    server: Server,
    path: String,
    is_whole: bool,
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if !self.is_whole {
            let forget = self.server.ask(Method::DELETE, self.path.as_str());
            // The server does it by itself in a day, if this doesn't get there.
            network().spawn(forget.done());
        }
    }
}

async fn put_in_parts(
    server: &Server,
    source: &Source,
    sealer: &Arc<Sealer>,
    told: watch::Sender<u64>,
) -> Result<String, NotSent> {
    let size = sealer.stored_size();
    let ask = server.post("upload_file/multipart", &json!({ "type": KIND, "size": size }));
    let room: RoomInParts = ask.send().await.map_err(NotSent::Server)?;
    let path = format!("upload_file/multipart/{}", room.name);
    let mut unfinished = Unfinished { server: server.clone(), path, is_whole: false };
    // Each has whole pieces, so that it can be encrypted by itself.
    let is_right = room.part_size > 0
        && room.part_size.is_multiple_of(PIECE + TAG)
        && room.part_count == size.div_ceil(room.part_size);
    if !is_right {
        return Err(NotSent::Server(Failure::odd()));
    }
    let pieces = room.part_size / (PIECE + TAG);
    let count = Arc::new(Count::new(room.part_count as usize, Some(told)));
    stream::iter(0..room.part_count)
        .map(|part| {
            let (server, source, sealer) = (server.clone(), source.clone(), sealer.clone());
            let (count, path) = (count.clone(), format!("{}/parts/{}", unfinished.path, part + 1));
            async move {
                let first = part * pieces;
                let sealed =
                    seal(&source, &sealer, first, pieces.min(sealer.pieces() - first)).await?;
                put_part(&server, &path, sealed, &count, part as usize).await
            }
        })
        .buffer_unordered(PARTS_AT_ONCE)
        .try_collect::<()>()
        .await?;
    let end = server.ask(Method::POST, format!("{}/complete", unfinished.path));
    end.done().await.map_err(NotSent::Server)?;
    unfinished.is_whole = true;
    Ok(room.file_url)
}

async fn put_part(
    server: &Server,
    path: &str,
    sealed: Bytes,
    count: &Arc<Count>,
    part: usize,
) -> Result<(), NotSent> {
    let mut tried = 1;
    loop {
        let sent = async {
            let ask = server.ask(Method::POST, path);
            let room: RoomForPart = ask.send().await.map_err(NotSent::Server)?;
            put(&room.url, sealed.clone(), None, count, part).await
        };
        let Err(why) = sent.await else { return Ok(()) };
        count.set(part, 0);
        if tried == TRIES {
            return Err(why);
        }
        sleep(Duration::from_secs(1) * tried).await;
        tried += 1;
    }
}

/// One that isn't encrypted, to an address the server gave for it.
pub(crate) async fn put_picture(
    url: String,
    file: Vec<u8>,
    kind: &'static str,
) -> Result<(), NotSent> {
    let mut work = Stops(network().spawn(async move {
        put(&url, file.into(), Some(kind), &Arc::new(Count::new(1, None)), 0).await
    }));
    (&mut work.0).await.unwrap_or(Err(NotSent::Store(None)))
}

async fn put(
    url: &str,
    sealed: Bytes,
    kind: Option<&str>,
    count: &Arc<Count>,
    part: usize,
) -> Result<(), NotSent> {
    let lost = NotSent::Store(None);
    let url = Url::parse(url).ok().filter(|url| is_safe(url, "http")).ok_or(lost.clone())?;
    let body = Body { rest: sealed, sent: 0, count: count.clone(), part };
    let mut ask = client().ok_or(lost.clone())?.put(url).body(reqwest::Body::wrap(body));
    if let Some(kind) = kind {
        ask = ask.header(CONTENT_TYPE, kind);
    }
    let answer = tokio::select! {
        answer = ask.send() => answer.map_err(|_| lost)?,
        () = count.stands_still(part, STILL) => return Err(lost),
    };
    match answer.status() {
        status if status.is_success() => Ok(()),
        status => Err(NotSent::Store(Some(status.as_u16()))),
    }
}

/// Not the one that fetches: its time without an answer would run out while a file's still going.
fn client() -> Option<&'static Client> {
    static CLIENT: OnceLock<Option<Client>> = OnceLock::new();
    let make = || {
        let client = Client::builder().redirect(redirect::Policy::none()).referer(false);
        client.connect_timeout(CONNECT).build().ok()
    };
    CLIENT.get_or_init(make).as_ref()
}

/// How many bytes of each part have gone.
struct Count {
    parts: Vec<AtomicU64>,
    told: Option<watch::Sender<u64>>,
}

impl Count {
    fn new(parts: usize, told: Option<watch::Sender<u64>>) -> Self {
        Self { parts: (0..parts).map(|_| AtomicU64::new(0)).collect(), told }
    }

    fn set(&self, part: usize, sent: u64) {
        self.parts[part].store(sent, Ordering::Relaxed);
        if let Some(told) = &self.told {
            // All of them are asked for while nobody else tells, so that the last to tell is right.
            told.send_modify(|all| {
                *all = self.parts.iter().map(|part| part.load(Ordering::Relaxed)).sum();
            });
        }
    }

    /// Once nothing more of this part has gone for so long.
    async fn stands_still(&self, part: usize, long: Duration) {
        let mut before = None;
        loop {
            let now = Some(self.parts[part].load(Ordering::Relaxed));
            if now == before {
                return;
            }
            before = now;
            sleep(long).await;
        }
    }
}

/// What's sent, telling how much of it has been taken.
struct Body {
    rest: Bytes,
    sent: u64,
    count: Arc<Count>,
    part: usize,
}

impl http_body::Body for Body {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        if self.rest.is_empty() {
            return Poll::Ready(None);
        }
        let step = self.rest.len().min(STEP);
        let now = self.rest.split_to(step);
        self.sent += now.len() as u64;
        self.count.set(self.part, self.sent);
        Poll::Ready(Some(Ok(Frame::data(now))))
    }

    fn is_end_stream(&self) -> bool {
        self.rest.is_empty()
    }

    /// Stores take nothing whose length isn't said first.
    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.rest.len() as u64)
    }
}

#[cfg(test)]
mod tests;
