//! A video on another server that comes as a list of files, one after the other: HLS, as a media server gives one it converts
//! while it's watched. Whoever asks for a piece of it makes the server start converting there.

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use reqwest::{Client, StatusCode};
use tokio::sync::Mutex;
use url::Url;

use super::Want;
use super::remote::body;
use crate::outside::Outside;
use crate::server::{Stops, network};

/// How often a file is asked for, and how long after the last time: it may still be converted.
const TRIES: u32 = 4;
const AGAIN: Duration = Duration::from_secs(1);
/// How far ahead they're fetched, and how many at most.
const AHEAD: Duration = Duration::from_secs(30);
const MOST_AHEAD: usize = 10;
/// Kept of those that were read, for a jump of a few seconds.
const KEPT: usize = 3;
const MOST_LIST: u64 = 16 * 1024 * 1024;
const MOST_BYTES: u64 = 64 * 1024 * 1024;

type File = Arc<Vec<u8>>;

pub struct Reel {
    client: Client,
    files: Vec<Url>,
    starts: Vec<Duration>,
    length: Duration,
    want: Want,
    kept: VecDeque<(usize, File)>,
    coming: VecDeque<(usize, Stops<io::Result<Vec<u8>>>)>,
    /// They come one by one, in the order they were asked for: the server converts them that way.
    turn: Arc<Mutex<()>>,
}

impl Reel {
    /// Reads the list. It waits, so not on the window's thread.
    pub(crate) fn open(outside: &Outside, address: &str, want: &Want) -> io::Result<Self> {
        let mut want = want.clone();
        let mut list = outside.url(address).ok_or(io::ErrorKind::InvalidInput)?;
        let client = outside.client().clone();
        // The first may only say how good each of several lists is.
        for _ in 0..2 {
            let file = wait(&mut want, start(&client, &list, MOST_LIST, None))?;
            match read(&String::from_utf8_lossy(&file)) {
                Some(List::Of(next)) => list = beside(outside, &list, &next)?,
                Some(List::Files(files)) => {
                    let mut length = Duration::ZERO;
                    let mut starts = Vec::with_capacity(files.len());
                    for (lasts, _) in &files {
                        starts.push(length);
                        length += *lasts;
                    }
                    let files = files.iter().map(|(_, name)| beside(outside, &list, name));
                    let files = files.collect::<io::Result<_>>()?;
                    let (kept, coming) = (VecDeque::new(), VecDeque::new());
                    let turn = Arc::default();
                    return Ok(Self { client, files, starts, length, want, kept, coming, turn });
                }
                None => break,
            }
        }
        Err(io::ErrorKind::InvalidData.into())
    }

    /// When each begins.
    pub fn starts(&self) -> &[Duration] {
        &self.starts
    }

    pub fn length(&self) -> Duration {
        self.length
    }

    /// One of them, and has the next ones fetched.
    pub fn fetch(&mut self, which: usize) -> io::Result<File> {
        if let Some((_, file)) = self.kept.iter().find(|(kept, _)| *kept == which) {
            return Ok(file.clone());
        }
        let from = *self.starts.get(which).ok_or(io::ErrorKind::InvalidInput)?;
        // Those before it won't be read any more, nor those after a jump back.
        let soon = self.starts[which..].iter().take(MOST_AHEAD + 1);
        let last = which + soon.take_while(|start| **start < from + AHEAD).count();
        self.coming.retain(|(coming, _)| (which..last).contains(coming));
        let mut next = self.coming.back().map_or(which, |(coming, _)| coming + 1);
        if self.coming.front().is_some_and(|(coming, _)| *coming != which) {
            self.coming.clear();
            next = which;
        }
        for piece in next..last {
            self.coming.push_back((piece, self.start(piece)));
        }
        let Some((_, work)) = self.coming.pop_front() else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let file = match wait(&mut self.want, work) {
            Err(error) if error.kind() == io::ErrorKind::ConnectionAborted => return Err(error),
            // It was asked for a while ago: it may be there now.
            Err(_) => {
                self.coming.clear();
                let work = self.start(which);
                wait(&mut self.want, work)?
            }
            Ok(file) => file,
        };
        let file = Arc::new(file);
        self.kept.push_back((which, file.clone()));
        if self.kept.len() > KEPT {
            self.kept.pop_front();
        }
        Ok(file)
    }

    fn start(&self, piece: usize) -> Stops<io::Result<Vec<u8>>> {
        start(&self.client, &self.files[piece], MOST_BYTES, Some(self.turn.clone()))
    }
}

/// `ConnectionAborted`: nobody wants it any more.
fn wait(want: &mut Want, mut work: Stops<io::Result<Vec<u8>>>) -> io::Result<Vec<u8>> {
    let done = want.wait(&mut work.0);
    done.ok_or(io::ErrorKind::ConnectionAborted)?.map_err(io::Error::other)?
}

fn start(
    client: &Client,
    url: &Url,
    most: u64,
    turn: Option<Arc<Mutex<()>>>,
) -> Stops<io::Result<Vec<u8>>> {
    let (client, url) = (client.clone(), url.clone());
    Stops(network().spawn(async move {
        let _turn = match &turn {
            Some(turn) => Some(turn.lock().await),
            None => None,
        };
        let mut tries = 1;
        loop {
            match file(&client, &url, most).await {
                Err(error) if error.kind() != io::ErrorKind::NotFound && tries < TRIES => {
                    tries += 1;
                    tokio::time::sleep(AGAIN).await;
                }
                done => return done,
            }
        }
    }))
}

/// `NotFound`: it's no use to ask again.
async fn file(client: &Client, url: &Url, most: u64) -> io::Result<Vec<u8>> {
    // An error of it would say the address, which has the media server's token in it.
    let answer = client.get(url.clone()).send().await;
    let answer = answer.map_err(|error| io::Error::other(error.without_url()))?;
    match answer.status() {
        StatusCode::OK => body(answer, most).await,
        status if status.is_server_error() => Err(io::ErrorKind::ConnectionReset.into()),
        _ => Err(io::ErrorKind::NotFound.into()),
    }
}

/// What a list names, which is beside it unless it says otherwise.
fn beside(outside: &Outside, list: &Url, name: &str) -> io::Result<Url> {
    let url = list.join(name).map_err(|_| io::ErrorKind::InvalidData)?;
    outside.url(url.as_str()).ok_or(io::ErrorKind::InvalidData.into())
}

#[derive(Debug, PartialEq)]
enum List {
    /// Of lists: the best one.
    Of(String),
    /// How long each lasts, and its address.
    Files(Vec<(Duration, String)>),
}

/// None if it isn't one we can play: it has to be whole, of files that need nothing else.
fn read(text: &str) -> Option<List> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    if lines.next()? != "#EXTM3U" {
        return None;
    }
    let (mut best, mut files) = (None, Vec::new());
    let (mut good, mut lasts, mut is_whole) = (None, None, false);
    for line in lines {
        if let Some(about) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let bandwidth = about.split(',').find_map(|part| part.strip_prefix("BANDWIDTH="));
            good = Some(bandwidth.and_then(|bandwidth| bandwidth.parse::<u64>().ok()).unwrap_or(0));
        } else if let Some(about) = line.strip_prefix("#EXTINF:") {
            let seconds: f64 = about.split(',').next()?.trim().parse().ok()?;
            lasts = Some(Duration::try_from_secs_f64(seconds).ok()?);
        } else if let Some(key) = line.strip_prefix("#EXT-X-KEY:") {
            if !key.split(',').any(|part| part == "METHOD=NONE") {
                return None;
            }
        } else if line.starts_with("#EXT-X-MAP:") || line.starts_with("#EXT-X-BYTERANGE:") {
            return None;
        } else if line == "#EXT-X-ENDLIST" {
            is_whole = true;
        } else if !line.starts_with('#') {
            if let Some(good) = good.take() {
                if best.as_ref().is_none_or(|(than, _)| good > *than) {
                    best = Some((good, line.to_owned()));
                }
            } else {
                files.push((lasts.take()?, line.to_owned()));
            }
        }
    }
    match best {
        Some((_, list)) => Some(List::Of(list)),
        None => (is_whole && !files.is_empty()).then_some(List::Files(files)),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::super::wanted;
    use super::*;
    use crate::outside::a_site::{found, site};

    #[test]
    fn lists_are_read() {
        let lists = "#EXTM3U\n#EXT-X-STREAM-INF:AVERAGE-BANDWIDTH=9,BANDWIDTH=5,CODECS=\"a,b\"\nlow.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=70\r\nhigh.m3u8?a=b\r\n";
        assert_eq!(read(lists), Some(List::Of("high.m3u8?a=b".into())));
        let files = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-KEY:METHOD=NONE\n\n#EXTINF:3.000000, nodesc\n0.ts\n\
            #EXTINF:1.5,\n#EXT-X-DISCONTINUITY\n1.ts\n#EXT-X-ENDLIST";
        let ms = Duration::from_millis;
        let both = vec![(ms(3000), "0.ts".into()), (ms(1500), "1.ts".into())];
        assert_eq!(read(files), Some(List::Files(both)));
        for bad in [
            "",
            "<html>",
            "#EXTM3U\n#EXT-X-ENDLIST",
            // Still being made.
            "#EXTM3U\n#EXTINF:3,\n0.ts",
            "#EXTM3U\n0.ts\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXTINF:-3,\n0.ts\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXTINF:nan,\n0.ts\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key\"\n#EXTINF:3,\n0.ts\n#EXT-X-ENDLIST",
            "#EXTM3U\n#EXT-X-MAP:URI=\"first\"\n#EXTINF:3,\n0.mp4\n#EXT-X-ENDLIST",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    /// Nothing, if it was given up before it asked.
    fn path(request: &str) -> String {
        request.split(' ').nth(1).unwrap_or_default().into()
    }

    #[test]
    fn the_next_ones_come_ahead_in_order() {
        let has_failed = AtomicBool::new(false);
        let (there, asked) = site(move |request| match path(request).as_str() {
            "/films/all.m3u8?key=1" => {
                found(b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\none/list.m3u8?key=1")
            }
            "/films/one/list.m3u8?key=1" => {
                let files = (0..40).map(|n| format!("#EXTINF:6,\n{n}.ts?key=1\n"));
                let files: String = files.collect();
                found(format!("#EXTM3U\n{files}#EXT-X-ENDLIST\n").as_bytes())
            }
            // It wasn't ready.
            "/films/one/1.ts?key=1" if !has_failed.swap(true, Ordering::SeqCst) => {
                b"HTTP/1.1 503 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()
            }
            path => found(path.as_bytes()),
        });
        let outside = Outside::made(true).unwrap();
        let (wanted, want) = wanted();
        let mut reel = outside.reel(&format!("{there}/films/all.m3u8?key=1"), &want).unwrap();
        assert_eq!(reel.length(), Duration::from_secs(240));
        assert_eq!(reel.starts()[39], Duration::from_secs(234));
        let is = |file: File, n: u32| *file == format!("/films/one/{n}.ts?key=1").into_bytes();
        for n in 0..3 {
            assert!(is(reel.fetch(n as usize).unwrap(), n));
        }
        // 30 seconds ahead of the last, one by one.
        let mut asks = Vec::new();
        while asks.len() < 10 {
            asks.push(path(&asked.recv_timeout(Duration::from_secs(5)).unwrap()));
        }
        let names = [0, 1, 1, 2, 3, 4, 5, 6].map(|n| format!("/films/one/{n}.ts?key=1"));
        assert_eq!(asks[2..], names);
        // It has these.
        assert!(is(reel.fetch(0).unwrap(), 0) && is(reel.fetch(3).unwrap(), 3));
        // Another place: nothing in between is asked for.
        assert!(is(reel.fetch(38).unwrap(), 38) && is(reel.fetch(39).unwrap(), 39));
        let asks: Vec<_> = asked.try_iter().map(|request| path(&request)).collect();
        assert!(asks.iter().any(|path| path.contains("/38.")), "{asks:?}");
        assert!(!asks.iter().any(|path| path.contains("/20.")), "{asks:?}");
        assert!(reel.fetch(40).is_err());
        drop(wanted);
        assert_eq!(reel.fetch(20).unwrap_err().kind(), io::ErrorKind::ConnectionAborted);
    }
}
