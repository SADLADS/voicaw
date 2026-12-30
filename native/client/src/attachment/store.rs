//! Fetching the server's files: decrypted and checked a piece at a time as they come, so that a big one is never in
//! memory whole when it's saved (`attachmentCache.js`, `attachmentSave.js`).

use std::fs::{self, File};
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use reqwest::{Client, redirect};
use tokio::sync::{Semaphore, mpsc, watch};
use url::Url;

use super::{Address, Error, Opener, Reader, Remote, Source, Stream, Want, Whole};
use crate::server::{Stops, heavy, is_safe, network};

const CONNECT: Duration = Duration::from_secs(10);
const SILENCE: Duration = Duration::from_secs(30);
/// Those that somebody only looks at.
const AT_ONCE: usize = 6;
/// No server keeps larger ones (`attachmentCache.js`), but for what encrypting adds.
const MOST_BYTES: u64 = 501 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failed {
    /// It isn't there, or it stopped coming.
    Network,
    /// It isn't what its message says it is.
    Damaged,
    /// It couldn't be written.
    Disk,
}

/// What a message has the address of.
#[derive(Clone, Debug, PartialEq)]
pub enum Stored {
    File(Arc<Address>),
    /// Of a picture, video or document, if there's one.
    Small(Arc<Address>),
    /// Of before they were encrypted.
    Plain(String),
}

/// How far one is, from 0 to 1.
pub type Progress = watch::Sender<f32>;

/// Where the server's files are. Copies are the same.
#[derive(Clone)]
pub struct Store {
    client: Client,
    places: Arc<Semaphore>,
}

impl Store {
    /// Reads the system's certificates, which takes some milliseconds. None if there are none to use.
    pub fn get() -> Option<&'static Self> {
        static STORE: OnceLock<Option<Store>> = OnceLock::new();
        let make = || {
            let client = Client::builder()
                // It never sends anybody elsewhere.
                .redirect(redirect::Policy::none())
                .referer(false)
                .connect_timeout(CONNECT)
                .read_timeout(SILENCE);
            Some(Self { client: client.build().ok()?, places: Arc::new(Semaphore::new(AT_ONCE)) })
        };
        STORE.get_or_init(make).as_ref()
    }

    /// All of it, to be looked at. It stops when nobody waits any more.
    pub async fn whole(&self, stored: Stored) -> Result<Vec<u8>, Failed> {
        self.whole_told(stored, Progress::new(0.)).await
    }

    /// Likewise, and tells how far it is.
    pub async fn whole_told(&self, stored: Stored, told: Progress) -> Result<Vec<u8>, Failed> {
        if let Stored::File(of) | Stored::Small(of) = &stored
            && let Some(here) = &of.here
        {
            if let Stored::Small(_) = stored {
                return here.small.as_ref().map(|small| small.to_vec()).ok_or(Failed::Disk);
            }
            let file = here.file.clone();
            return heavy(move || copied(&file, Vec::new())).await;
        }
        let _place = self.places.acquire().await.map_err(|_| Failed::Network)?;
        self.read(stored, Vec::new(), told).await
    }

    /// To be read while it comes, for a player. It waits, so not on the window's thread.
    pub fn stream(&self, of: &Arc<Address>, want: &Want) -> Result<Box<dyn Stream>, Failed> {
        if let Some(here) = &of.here {
            want.has(vec![(0., 1.)]);
            return here.file.open().map_err(|_| Failed::Disk);
        }
        let url =
            Url::parse(&of.url).ok().filter(|url| is_safe(url, "http")).ok_or(Failed::Network)?;
        if of.is_plain {
            let remote = Remote::new(self.client.clone(), url, want);
            return remote.open().map_err(|_| Failed::Network);
        }
        let (Some(nonce), Some(size)) = (&of.nonce, of.size) else {
            // The older kind can only be opened whole.
            let whole =
                want.clone().wait(self.clone().whole_of(of.clone())).ok_or(Failed::Network)??;
            want.has(vec![(0., 1.)]);
            return Ok(Box::new(Cursor::new(whole)));
        };
        let opener = Opener::new(&of.key, nonce, size).map_err(|_| Failed::Damaged)?;
        Ok(Box::new(Reader::new(opener, Remote::new(self.client.clone(), url, want))))
    }

    async fn whole_of(self, of: Arc<Address>) -> Result<Vec<u8>, Failed> {
        self.whole(Stored::File(of)).await
    }

    /// Decrypted into a file: only once it's all there and right is it called that.
    pub async fn save(&self, of: Arc<Address>, to: PathBuf, told: Progress) -> Result<(), Failed> {
        let part = Part::new(&to).map_err(|_| Failed::Disk)?;
        let part = match &of.here {
            Some(here) => {
                let file = here.file.clone();
                heavy(move || copied(&file, part)).await?
            }
            None => self.read(Stored::File(of), part, told).await?,
        };
        let end = move || part.end(&to).map_err(|_| Failed::Disk);
        network().spawn_blocking(end).await.map_err(|_| Failed::Disk)?
    }

    /// Gives `to` back with all of it in it.
    async fn read<To: Write + Send + 'static>(
        &self,
        stored: Stored,
        to: To,
        told: Progress,
    ) -> Result<To, Failed> {
        let (url, sort) = match &stored {
            Stored::Plain(url) => (url, Sort::Plain),
            Stored::Small(of) => {
                let sort = if of.nonce.is_some() { Whole::Poster } else { Whole::Thumbnail };
                (of.poster.as_ref().ok_or(Failed::Network)?, Sort::Whole(sort, of.key.clone()))
            }
            Stored::File(of) if of.is_plain => (&of.url, Sort::Plain),
            Stored::File(of) => {
                let sort = match (&of.nonce, of.size) {
                    (Some(nonce), Some(size)) => {
                        let opener = Opener::new(&of.key, nonce, size);
                        Sort::Pieces(Box::new(opener.map_err(|_| Failed::Damaged)?))
                    }
                    _ => Sort::Whole(Whole::File, of.key.clone()),
                };
                (&of.url, sort)
            }
        };
        let url = Url::parse(url).ok().filter(|url| is_safe(url, "http")).ok_or(Failed::Network)?;
        let expected = sort.stored_size();
        if expected.is_some_and(|expected| expected > MOST_BYTES) {
            return Err(Failed::Damaged);
        }
        // A few of what came last, for a disk that's slower than the network.
        let (give, take) = mpsc::channel(8);
        let client = self.client.clone();
        let mut fetching =
            Stops(network().spawn(async move { fetch(&client, url, expected, give, told).await }));
        let opened = network().spawn_blocking(move || sort.open(take, to));
        let fetched = (&mut fetching.0).await.unwrap_or(Err(Failed::Network));
        let opened = opened.await.unwrap_or(Err(Failed::Damaged));
        // That it wasn't right, or couldn't be written, also ends fetching it.
        match (fetched, opened) {
            (_, Err(Failed::Disk)) => Err(Failed::Disk),
            (Ok(()), opened) => opened,
            (Err(failed), _) => Err(failed),
        }
    }
}

/// Gives `to` back with all of a file on this device in it.
fn copied<To: Write>(from: &Source, mut to: To) -> Result<To, Failed> {
    let copied = from.open().and_then(|mut from| io::copy(&mut from, &mut to));
    copied.map(|_| to).map_err(|_| Failed::Disk)
}

/// Gives what comes to whoever opens it. That they've stopped taking it is `Damaged`: it's told by them why.
async fn fetch(
    client: &Client,
    url: Url,
    expected: Option<u64>,
    give: mpsc::Sender<Vec<u8>>,
    told: Progress,
) -> Result<(), Failed> {
    let answer = client.get(url).send().await.map_err(|_| Failed::Network)?;
    let mut answer = answer
        .error_for_status()
        .ok()
        .filter(|it| it.status().is_success())
        .ok_or(Failed::Network)?;
    let most = expected.unwrap_or(MOST_BYTES);
    let all = expected.or(answer.content_length());
    if all.is_some_and(|all| all > MOST_BYTES) {
        return Err(Failed::Damaged);
    }
    let mut came = 0;
    while let Some(bytes) = answer.chunk().await.map_err(|_| Failed::Network)? {
        came += bytes.len() as u64;
        if came > most {
            return Err(Failed::Damaged);
        }
        give.send(bytes.into()).await.map_err(|_| Failed::Damaged)?;
        if let Some(all) = all {
            let now = came as f32 / all.max(1) as f32;
            // Only what's seen of it.
            told.send_if_modified(|before| {
                let is_more = (now * 100.).floor() > (*before * 100.).floor();
                if is_more {
                    *before = now.min(1.);
                }
                is_more
            });
        }
    }
    Ok(())
}

/// How it's encrypted.
enum Sort {
    Plain,
    Whole(Whole, String),
    Pieces(Box<Opener>),
}

impl Sort {
    fn stored_size(&self) -> Option<u64> {
        match self {
            Self::Pieces(opener) => Some(opener.stored_size()),
            _ => None,
        }
    }

    fn open<To: Write>(self, mut from: mpsc::Receiver<Vec<u8>>, mut to: To) -> Result<To, Failed> {
        let write = |to: &mut To, bytes: &[u8]| to.write_all(bytes).map_err(|_| Failed::Disk);
        let damaged = |_: Error| Failed::Damaged;
        match self {
            Self::Plain => {
                while let Some(bytes) = from.blocking_recv() {
                    write(&mut to, &bytes)?;
                }
            }
            Self::Whole(whole, key) => {
                let mut all = Vec::new();
                while let Some(bytes) = from.blocking_recv() {
                    all.extend_from_slice(&bytes);
                }
                write(&mut to, &whole.open(&key, all).map_err(damaged)?)?;
            }
            Self::Pieces(opener) => {
                let mut piece = 0;
                let mut stored = Vec::new();
                while let Some(bytes) = from.blocking_recv() {
                    let mut rest = &bytes[..];
                    while !rest.is_empty() {
                        if piece == opener.pieces() {
                            return Err(Failed::Damaged);
                        }
                        let missing = opener.stored_length(piece) as usize - stored.len();
                        let (now, later) = rest.split_at(missing.min(rest.len()));
                        stored.extend_from_slice(now);
                        rest = later;
                        if now.len() == missing {
                            opener.open(piece, &mut stored).map_err(damaged)?;
                            write(&mut to, &stored)?;
                            stored.clear();
                            piece += 1;
                        }
                    }
                }
                if piece < opener.pieces() {
                    return Err(Failed::Damaged);
                }
            }
        }
        Ok(to)
    }
}

/// A file that's still being written, beside where it's going to be. It's gone again unless it's ended.
struct Part {
    file: Option<File>,
    path: PathBuf,
}

impl Part {
    fn new(to: &Path) -> io::Result<Self> {
        let mut last = io::ErrorKind::AlreadyExists.into();
        // One that's there already isn't ours to write over.
        for number in 0..100 {
            let mut name = to.as_os_str().to_owned();
            name.push(if number == 0 { ".part".into() } else { format!(".{number}.part") });
            let path = PathBuf::from(name);
            match File::create_new(&path) {
                Ok(file) => return Ok(Self { file: Some(file), path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last = error,
                Err(error) => return Err(error),
            }
        }
        Err(last)
    }

    fn end(mut self, to: &Path) -> io::Result<()> {
        // Closed first: Windows moves no open file.
        self.file.take().map(|file| file.sync_all()).transpose()?;
        fs::rename(&self.path, to)?;
        self.path = PathBuf::new();
        mark(to);
        Ok(())
    }
}

/// As browsers mark what came from the internet: Windows then asks before it runs or trusts it. A drive that can't have
/// that has none. Other systems don't know it.
pub fn mark(file: &Path) {
    #[cfg(windows)]
    {
        let mut mark = file.as_os_str().to_owned();
        mark.push(":Zone.Identifier");
        let _ = fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    #[cfg(not(windows))]
    let _ = file;
}

impl Write for Part {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.as_mut().map_or(Err(io::ErrorKind::NotFound.into()), |file| file.write(bytes))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().map_or(Ok(()), Write::flush)
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.path.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// What a file can be called on any system, from what its message calls it: never a place (`safeFileName` in
/// `electron/fileSave.js`).
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let safe: String = last
        .chars()
        .map(|one| if one.is_control() || r#"<>:"/\|?*"#.contains(one) { '_' } else { one })
        .collect();
    // Windows takes no dots or spaces at the end.
    let safe: String = safe.trim().trim_end_matches(['.', ' ']).chars().take(200).collect();
    if safe.is_empty() { "download".into() } else { safe }
}

#[cfg(test)]
mod tests {
    use super::super::{PIECE, Sealer, wanted};
    use super::*;
    use crate::outside::a_site::{found, site};

    fn sealed(file: &[u8]) -> (Vec<u8>, Address) {
        let sealer = Sealer::new(file.len() as u64).unwrap();
        let (mut stored, mut rest) = (Vec::new(), file);
        (0..sealer.pieces()).for_each(|piece| sealer.seal(piece, &mut rest, &mut stored).unwrap());
        let address = format!(
            "https://x/a.bin#v=2&k={}&n={}&s={}&t=text/plain",
            sealer.key(),
            sealer.nonce(),
            file.len()
        );
        (stored, Address::read(&address).unwrap())
    }

    #[test]
    fn a_bots_files_are_as_they_are() {
        let file: Vec<u8> = (0..300_000).map(|n| (n % 251) as u8).collect();
        let whole = found(&file);
        let (there, _asked) = site(move |_| whole.clone());
        let (_, mut address) = sealed(b"");
        (address.url, address.key, address.nonce) = (there, String::new(), None);
        address.is_plain = true;
        let to = std::env::temp_dir().join(format!("voicaw-plain-{}", std::process::id()));
        assert_eq!(save(address.clone(), &to), (Ok(()), 1.));
        assert_eq!(fs::read(&to).unwrap(), file);
        fs::remove_file(&to).unwrap();
        let mut read = Vec::new();
        let (_still, want) = wanted();
        let mut stream = Store::get().unwrap().stream(&address.into(), &want).unwrap();
        stream.read_to_end(&mut read).unwrap();
        assert_eq!(read, file);
    }

    fn save(address: Address, to: &Path) -> (Result<(), Failed>, f32) {
        let (told, hears) = watch::channel(0.);
        let saved = Store::get().unwrap().save(Arc::new(address), to.to_owned(), told);
        (network().block_on(saved), *hears.borrow())
    }

    #[test]
    fn one_is_saved_as_it_was_or_not_at_all() {
        let folder = std::env::temp_dir().join(format!("voicaw-store-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for size in [0, 5, PIECE as usize, PIECE as usize * 3 + 7] {
            let file: Vec<u8> = (0..size).map(|n| (n % 251) as u8).collect();
            let (stored, mut address) = sealed(&file);
            let to = folder.join(format!("it-{size}"));
            let (right, whole) = (stored.clone(), found(&stored));
            let mut wrong = stored;
            *wrong.last_mut().unwrap() ^= 1;
            let (wrong, short) = (found(&wrong), found(&right[..right.len() - 1]));
            let (there, _asked) = site(move |line| match line {
                line if line.contains("/right") => whole.clone(),
                line if line.contains("/wrong") => wrong.clone(),
                line if line.contains("/short") => short.clone(),
                _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .into(),
            });
            for (path, expected) in
                [("wrong", Failed::Damaged), ("short", Failed::Damaged), ("gone", Failed::Network)]
            {
                address.url = format!("{there}/{path}");
                assert_eq!(save(address.clone(), &to).0, Err(expected), "{path} {size}");
                assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "something's left");
            }
            address.url = format!("{there}/right");
            assert_eq!(save(address.clone(), &to), (Ok(()), 1.));
            assert_eq!(fs::read(&to).unwrap(), file);
            fs::remove_file(&to).unwrap();
            let whole = Store::get().unwrap().whole(Stored::File(Arc::new(address)));
            assert_eq!(network().block_on(whole).unwrap(), file);
        }
        // What somebody else calls that stays as it is.
        let (stored, mut address) = sealed(b"it");
        let whole = found(&stored);
        let (there, _asked) = site(move |_| whole.clone());
        address.url = there;
        let (to, theirs) = (folder.join("a"), folder.join("a.part"));
        fs::write(&theirs, "theirs").unwrap();
        assert_eq!(save(address, &to).0, Ok(()));
        assert_eq!(
            (fs::read(&to).unwrap(), fs::read(&theirs).unwrap()),
            (b"it".into(), b"theirs".into())
        );
        fs::remove_dir_all(&folder).unwrap();
        let (_, mut address) = sealed(b"it");
        address.url = "http://127.0.0.1:9/a".into();
        assert_eq!(save(address, &folder.join("a")).0, Err(Failed::Disk));
    }

    #[test]
    fn names_are_never_places() {
        for (name, expected) in [
            ("a b.txt", "a b.txt"),
            ("../../etc/passwd", "passwd"),
            (r"C:\Windows\a.exe", "a.exe"),
            ("a:b?.txt", "a_b_.txt"),
            ("..", "download"),
            ("", "download"),
            ("a.txt. ", "a.txt"),
        ] {
            assert_eq!(safe_name(name), expected);
        }
    }
}
