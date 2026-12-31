//! A file on a server that's read while it comes: the parts that are asked for, and the next ones ahead of time.

use std::future::Future;
use std::io::{self, Cursor, Read, Seek};
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, RANGE};
use reqwest::{Client, Response, StatusCode};
use tokio::sync::watch;
use url::Url;

use super::reader::Fetch;
use super::{PIECE, Reader};
use crate::server::{Stops, network};

/// Before one that didn't come is asked for once more.
const AGAIN: Duration = Duration::from_secs(1);
/// Of one that a server only gives whole.
const MOST_WHOLE: u64 = 64 * 1024 * 1024;

pub trait Stream: Read + Seek + Send {}

impl<It: Read + Seek + Send> Stream for It {}

/// For as long as somebody wants a file. Whoever waits for it stops once this is dropped.
pub struct Wanted {
    _still: watch::Sender<()>,
    here: Arc<Mutex<Parts>>,
}

/// Of a file, from 0 to 1.
type Parts = Vec<(f32, f32)>;

impl Wanted {
    /// What of it needn't be fetched now, from its start on.
    pub fn here(&self) -> Parts {
        self.here.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// For who waits.
#[derive(Clone)]
pub struct Want {
    still: watch::Receiver<()>,
    here: Arc<Mutex<Parts>>,
}

pub fn wanted() -> (Wanted, Want) {
    let (still, wants) = watch::channel(());
    let here = Arc::default();
    (Wanted { _still: still, here: Arc::clone(&here) }, Want { still: wants, here })
}

impl Want {
    /// Of it, so much needn't be fetched.
    pub(super) fn has(&self, parts: Parts) {
        *self.here.lock().unwrap_or_else(PoisonError::into_inner) = parts;
    }

    /// None if it isn't wanted any more.
    pub(super) fn wait<It>(&mut self, work: impl Future<Output = It>) -> Option<It> {
        network().block_on(async {
            tokio::select! {
                biased;
                _ = self.still.changed() => None,
                done = work => Some(done),
            }
        })
    }
}

type Part = io::Result<Vec<u8>>;

pub struct Remote {
    client: Client,
    url: Url,
    want: Want,
    ahead: Option<(RangeInclusive<u64>, Stops<Part>)>,
}

impl Remote {
    pub(crate) fn new(client: Client, url: Url, want: &Want) -> Self {
        Self { client, url, want: want.clone(), ahead: None }
    }

    fn start(&self, bytes: RangeInclusive<u64>) -> Stops<Part> {
        let (client, url) = (self.client.clone(), self.url.clone());
        Stops(network().spawn(async move {
            match part(&client, &url, &bytes).await {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    tokio::time::sleep(AGAIN).await;
                    part(&client, &url, &bytes).await
                }
                part => part,
            }
        }))
    }

    /// One that isn't encrypted, whose size only its server knows.
    pub(crate) fn open(mut self) -> io::Result<Box<dyn Stream>> {
        let (client, url) = (self.client.clone(), self.url.clone());
        let first = 0..=PIECE * 2 - 1;
        let begin = Stops(network().spawn(async move {
            let answer = ask(&client, &url, &first).await?;
            let all = match answer.status() {
                StatusCode::PARTIAL_CONTENT => Some(place(&answer).filter(|(from, _)| *from == 0)),
                _ => None,
            };
            let (size, most) = match all {
                Some(Some((_, size))) => (Some(size), (PIECE * 2).min(size)),
                Some(None) => return Err(io::ErrorKind::InvalidData.into()),
                None => (None, MOST_WHOLE),
            };
            Ok((size, body(answer, most).await?))
        }));
        let (size, first) = self.wait(begin)?;
        match size {
            Some(size) => Ok(Box::new(Reader::plain(size, &first, self))),
            None => {
                self.want.has(vec![(0., 1.)]);
                Ok(Box::new(Cursor::new(first)))
            }
        }
    }

    fn wait<It>(&mut self, mut work: Stops<io::Result<It>>) -> io::Result<It> {
        let done = self.want.wait(&mut work.0);
        done.ok_or(io::ErrorKind::ConnectionAborted)?.map_err(io::Error::other)?
    }
}

impl Fetch for Remote {
    fn fetch(&mut self, bytes: RangeInclusive<u64>) -> Part {
        let work = match self.ahead.take() {
            Some((coming, work)) if coming == bytes => work,
            _ => self.start(bytes),
        };
        self.wait(work)
    }

    fn soon(&mut self, bytes: RangeInclusive<u64>) {
        self.ahead = Some((bytes.clone(), self.start(bytes)));
    }

    fn kept(&mut self, parts: Vec<(f32, f32)>) {
        self.want.has(parts);
    }
}

/// `NotFound`: it's no use to ask again.
async fn ask(client: &Client, url: &Url, bytes: &RangeInclusive<u64>) -> io::Result<Response> {
    let range = format!("bytes={}-{}", bytes.start(), bytes.end());
    // Packed, its bytes would be others.
    let asked = client.get(url.clone()).header(RANGE, range).header(ACCEPT_ENCODING, "identity");
    let answer = asked.send().await.map_err(io::Error::other)?;
    match answer.status() {
        status if status.is_success() => Ok(answer),
        status if status.is_client_error() => Err(io::ErrorKind::NotFound.into()),
        _ => Err(io::ErrorKind::ConnectionReset.into()),
    }
}

async fn part(client: &Client, url: &Url, bytes: &RangeInclusive<u64>) -> Part {
    let answer = ask(client, url, bytes).await?;
    let wanted = bytes.end() - bytes.start() + 1;
    let is_it = answer.status() == StatusCode::PARTIAL_CONTENT
        && place(&answer).is_some_and(|(from, _)| from == *bytes.start());
    if !is_it {
        return Err(io::ErrorKind::NotFound.into());
    }
    let part = body(answer, wanted).await?;
    if part.len() as u64 == wanted { Ok(part) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
}

/// Where it begins, and how large the whole file is.
fn place(answer: &Response) -> Option<(u64, u64)> {
    let place = answer.headers().get(CONTENT_RANGE)?.to_str().ok()?.strip_prefix("bytes ")?;
    let (range, size) = place.split_once('/')?;
    Some((range.split_once('-')?.0.parse().ok()?, size.parse().ok().filter(|size| *size > 0)?))
}

pub(super) async fn body(mut answer: Response, most: u64) -> Part {
    let mut body = Vec::with_capacity(answer.content_length().unwrap_or(0).min(most) as usize);
    while let Some(bytes) = answer.chunk().await.map_err(io::Error::other)? {
        if (body.len() + bytes.len()) as u64 > most {
            return Err(io::ErrorKind::NotFound.into());
        }
        body.extend_from_slice(&bytes);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use std::io::SeekFrom;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use super::*;
    use crate::outside::a_site::{Asked, found, site};

    fn range(request: &str) -> Option<(usize, usize)> {
        let line = request.lines().find_map(|line| line.strip_prefix("range: bytes="))?;
        let (from, to) = line.split_once('-')?;
        Some((from.parse().ok()?, to.parse().ok()?))
    }

    fn asked(asked: &Asked) -> Vec<(u64, u64)> {
        let piece = |at: usize| at as u64 / PIECE;
        asked.try_iter().filter_map(|it| range(&it)).map(|(a, b)| (piece(a), piece(b))).collect()
    }

    /// Of a request's whole text.
    fn gives(file: Arc<Vec<u8>>) -> impl Fn(&str) -> Vec<u8> + Send + 'static {
        move |request| {
            let (from, to) = range(request).unwrap();
            let to = to.min(file.len() - 1);
            let head = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                file.len(),
                to - from + 1
            );
            [head.as_bytes(), &file[from..=to]].concat()
        }
    }

    fn remote(address: &str, want: &Want) -> Remote {
        Remote::new(Client::new(), Url::parse(address).unwrap(), want)
    }

    fn file(size: u64) -> Arc<Vec<u8>> {
        Arc::new((0..size).map(|n| (n % 251) as u8).collect())
    }

    #[test]
    fn it_is_read_in_parts_with_the_next_ahead() {
        let whole = file(PIECE * 30 + 5);
        let (there, asks) = site(gives(whole.clone()));
        let (wanted, want) = wanted();
        let mut stream = remote(&there, &want).open().unwrap();
        // The index at its end, then from the start on.
        let mut end = Vec::new();
        stream.seek(SeekFrom::End(-9)).unwrap();
        stream.read_to_end(&mut end).unwrap();
        assert_eq!(end, whole[whole.len() - 9..]);
        assert_eq!(asked(&asks), [(0, 1), (29, 30)]);
        assert_eq!(wanted.here(), [(0., 2. / 31.), (29. / 31., 1.)]);
        let mut all = Vec::new();
        stream.seek(SeekFrom::Start(0)).unwrap();
        stream.read_to_end(&mut all).unwrap();
        assert!(all == *whole);
        // What was read of the end is the first to be let go of.
        assert_eq!(asked(&asks), [(2, 3), (4, 7), (8, 15), (16, 23), (24, 30)]);
    }

    #[test]
    fn one_that_only_comes_whole_is_kept() {
        let whole = file(PIECE * 3);
        let answer = found(&whole);
        let (there, _asks) = site(move |_| answer.clone());
        let mut all = Vec::new();
        let (wanted, want) = wanted();
        remote(&there, &want).open().unwrap().read_to_end(&mut all).unwrap();
        assert!(all == *whole);
        assert_eq!(wanted.here(), [(0., 1.)]);
    }

    #[test]
    fn it_is_asked_for_again_once_unless_it_isn_t_there() {
        let whole = file(PIECE * 2);
        let gives = gives(whole.clone());
        let count = Arc::new(AtomicUsize::new(0));
        let counts = count.clone();
        let (there, _asks) = site(move |request| match counts.fetch_add(1, Ordering::SeqCst) {
            0 => Vec::new(),
            1 => gives(request),
            _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
        });
        let (_wanted, want) = wanted();
        let mut remote = remote(&there, &want);
        assert!(remote.fetch(5..=PIECE).unwrap() == whole[5..=PIECE as usize]);
        assert_eq!(remote.fetch(5..=PIECE).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(count.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn nobody_waits_for_what_isn_t_wanted() {
        // It never answers.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let there = format!("http://{}", listener.local_addr().unwrap());
        let (wanted, want) = wanted();
        let mut remote = remote(&there, &want);
        let waits = std::thread::spawn(move || remote.fetch(0..=9).unwrap_err().kind());
        std::thread::sleep(Duration::from_millis(100));
        let began = Instant::now();
        drop(wanted);
        assert_eq!(waits.join().unwrap(), io::ErrorKind::ConnectionAborted);
        assert!(began.elapsed() < Duration::from_secs(1));
    }
}
