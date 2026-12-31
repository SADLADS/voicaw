//! Pictures and videos from other sites, which links in messages lead to. Anybody can have written those, so nothing but the public
//! internet is ever asked (`electron/safeFetch.js`), and no site is told more than that somebody wants it.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::ACCEPT;
use reqwest::{Client, ClientBuilder, redirect};
use tokio::sync::Semaphore;
use url::{Host, Url};

use crate::attachment::{Reel, Remote, Stream, Want};
use crate::server::{Stops, network};

const CONNECT: Duration = Duration::from_secs(10);
/// How long it may stop for.
const SILENCE: Duration = Duration::from_secs(20);
const MOST_REDIRECTS: usize = 5;
const AT_ONCE: usize = 6;
/// Of one picture.
const MOST_BYTES: usize = 32 * 1024 * 1024;
/// Sites give nothing to who doesn't say anything. It isn't said whose app it is, nor which.
const NAME: &str = "Mozilla/5.0";
const PICTURES: &str = "image/webp,image/apng,image/png,image/jpeg,image/gif,image/*;q=0.8";

fn is_public_v4(address: Ipv4Addr) -> bool {
    let is_in = |start: [u8; 4], long: u32| {
        (address.to_bits() ^ Ipv4Addr::from(start).to_bits()) >> (32 - long) == 0
    };
    let ours = [
        ([0, 0, 0, 0], 8),
        ([10, 0, 0, 0], 8),
        ([100, 64, 0, 0], 10),
        ([127, 0, 0, 0], 8),
        ([169, 254, 0, 0], 16),
        ([172, 16, 0, 0], 12),
        ([192, 0, 0, 0], 24),
        ([192, 0, 2, 0], 24),
        ([192, 168, 0, 0], 16),
        ([198, 18, 0, 0], 15),
        ([198, 51, 100, 0], 24),
        ([203, 0, 113, 0], 24),
        ([224, 0, 0, 0], 4),
        ([240, 0, 0, 0], 4),
    ];
    !ours.into_iter().any(|(start, long)| is_in(start, long))
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    let parts = address.segments();
    let inner = || Ipv4Addr::from_bits(u32::from(parts[6]) << 16 | u32::from(parts[7]));
    match parts {
        // One of the others, carried in it.
        [0, 0, 0, 0, 0, 0xffff, ..] | [0x64, 0xff9b, 0, 0, 0, 0, ..] => is_public_v4(inner()),
        [0, 0, 0, 0, 0, 0, ..]
        | [0x64, 0xff9b, 1, ..]
        | [0x100, 0, 0, 0, ..]
        | [0x2001, 0, ..]
        | [0x2001, 0xdb8, ..]
        | [0x2002, ..]
        | [0xfc00..=0xfdff, ..]
        | [0xfe80..=0xfeff, ..]
        | [0xff00..=0xffff, ..] => false,
        _ => true,
    }
}

/// Not this computer, nor one beside it.
fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

/// What a name stands for, of which only public ones are connected to: it can't be another one by then.
struct Public;

impl Resolve for Public {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let found: Vec<SocketAddr> = found.filter(|one| is_public(one.ip())).collect();
            if found.is_empty() {
                return Err("it isn't a public address".into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

/// An address written as numbers is never looked up.
pub(crate) fn may_be_asked(url: &Url) -> bool {
    let is_there = match url.host() {
        // Whoever stands between, if the system has one, would ask itself.
        Some(Host::Domain(name)) => name != "localhost" && !name.ends_with(".localhost"),
        Some(Host::Ipv4(address)) => is_public_v4(address),
        Some(Host::Ipv6(address)) => is_public_v6(address),
        None => false,
    };
    is_there && url.username().is_empty() && url.password().is_none()
}

/// `is_open`: only a test may ask this computer. `may`: which addresses may be asked, when one's sent on to them too.
pub(crate) fn client(
    is_open: bool,
    name: &str,
    may: impl Fn(&Url) -> bool + Send + Sync + 'static,
) -> ClientBuilder {
    let redirects = redirect::Policy::custom(move |to| {
        if to.previous().len() > MOST_REDIRECTS || !may(to.url()) { to.stop() } else { to.follow() }
    });
    let client = Client::builder()
        .user_agent(name)
        .referer(false)
        .redirect(redirects)
        .connect_timeout(CONNECT);
    if is_open { client } else { client.dns_resolver(Arc::new(Public)) }
}

/// Every site but the server. Copies are the same.
#[derive(Clone)]
pub struct Outside {
    client: Client,
    places: Arc<Semaphore>,
    /// Only a test may ask this computer, or a program that's driven by one.
    is_open: bool,
}

impl Outside {
    /// None if the system has no certificates.
    pub fn new() -> Option<Self> {
        Self::made(false)
    }

    /// To see how a site on this computer is played, without the internet.
    #[cfg(feature = "drive")]
    pub fn open_to_this_computer() -> Option<Self> {
        Self::made(true)
    }

    pub(crate) fn made(is_open: bool) -> Option<Self> {
        let may = move |url: &Url| is_open || may_be_asked(url);
        let client = client(is_open, NAME, may).https_only(!is_open).read_timeout(SILENCE);
        let places = Arc::new(Semaphore::new(AT_ONCE));
        Some(Self { client: client.build().ok()?, places, is_open })
    }

    /// A video or sound there, to be read while it comes. It waits, so not on the window's thread.
    pub fn stream(&self, address: &str, want: &Want) -> io::Result<Box<dyn Stream>> {
        let url = self.url(address).ok_or(io::ErrorKind::InvalidInput)?;
        Remote::new(self.client.clone(), url, want).open()
    }

    /// A video there that comes in pieces. It waits too.
    pub fn reel(&self, address: &str, want: &Want) -> io::Result<Reel> {
        Reel::open(self, address, want)
    }

    pub(crate) fn client(&self) -> &Client {
        &self.client
    }

    /// Where it may be asked for.
    pub(crate) fn url(&self, address: &str) -> Option<Url> {
        let mut url = Url::parse(address).ok()?;
        // As a browser does with a picture on an encrypted page.
        if url.scheme() == "http" && !self.is_open {
            url.set_scheme("https").ok()?;
        }
        (self.is_open || may_be_asked(&url)).then_some(url)
    }

    /// The file at an address, if there's one that isn't too long. It stops when nobody waits any more.
    pub async fn picture(&self, address: &str) -> Option<Vec<u8>> {
        let url = self.url(address)?;
        let this = self.clone();
        let mut work = Stops(network().spawn(async move { this.fetch(url).await }));
        (&mut work.0).await.ok()?
    }

    async fn fetch(&self, url: Url) -> Option<Vec<u8>> {
        let _place = self.places.acquire().await.ok()?;
        let answer = self.client.get(url).header(ACCEPT, PICTURES).send().await.ok()?;
        let mut answer = answer.error_for_status().ok().filter(|it| it.status().is_success())?;
        let is_too_long = |length: usize| length > MOST_BYTES;
        let told = answer.content_length().and_then(|length| usize::try_from(length).ok());
        if told.is_some_and(is_too_long) {
            return None;
        }
        let mut file = Vec::with_capacity(told.unwrap_or_default());
        while let Some(more) = answer.chunk().await.ok()? {
            if is_too_long(file.len() + more.len()) {
                return None;
            }
            file.extend_from_slice(&more);
        }
        Some(file)
    }
}

/// One on this computer, for tests to ask.
#[cfg(test)]
pub(crate) mod a_site {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Answers each with what `answer` makes of it, and gives back all that's asked.
    pub fn site(answer: impl Fn(&str) -> Vec<u8> + Send + 'static) -> (String, Asked) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (tell, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut read = [0; 4096];
                let length = stream.read(&mut read).unwrap_or(0);
                let request = String::from_utf8_lossy(&read[..length]).into_owned();
                // Told first: whoever has the answer may look at once.
                let answer = answer(&request);
                let is_heard = tell.send(request).is_ok();
                // It may have heard enough.
                let _ = stream.write_all(&answer);
                if !is_heard {
                    return;
                }
            }
        });
        (address, asked)
    }

    pub type Asked = std::sync::mpsc::Receiver<String>;

    pub fn found(file: &[u8]) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            file.len()
        );
        [head.as_bytes(), file].concat()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::a_site::{found, site};
    use super::*;

    #[test]
    fn only_public_addresses_are() {
        let recorded: Value =
            serde_json::from_str(include_str!("../../vectors/data/links.json")).unwrap();
        for one in recorded["addresses"].as_array().unwrap() {
            let address: IpAddr = one[0].as_str().unwrap().parse().unwrap();
            assert_eq!(is_public(address), one[1], "{address}");
        }
        for (link, may) in [
            ("https://127.0.0.1/a.png", false),
            ("https://[::1]/a.png", false),
            // The same, written otherwise.
            ("https://2130706433/a.png", false),
            ("https://0x7f.1/a.png", false),
            ("https://ann:secret@example.com/a.png", false),
            ("https://localhost/a.png", false),
            ("https://a.localhost/a.png", false),
            ("https://1.1.1.1/a.png", true),
            ("https://example.com/a.png", true),
        ] {
            assert_eq!(may_be_asked(&Url::parse(link).unwrap()), may, "{link}");
        }
    }

    fn moved(to: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .into()
    }

    #[test]
    fn a_picture_is_fetched_and_nothing_is_told_on() {
        let (address, asked) = site(|line| match line {
            line if line.contains("/first") => moved("/then"),
            line if line.contains("/round") => moved("/round"),
            line if line.contains("/then") => found(b"a picture"),
            _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 4\r\nConnection: close\r\n\r\ngone"
                .into(),
        });
        let outside = Outside::made(true).unwrap();
        let get = |path: &str| network().block_on(outside.picture(&format!("{address}{path}")));
        assert_eq!(get("/first").as_deref(), Some(b"a picture".as_slice()));
        let first = asked.recv().unwrap().to_lowercase();
        let then = asked.recv().unwrap().to_lowercase();
        for request in [first, then] {
            assert!(!request.contains("referer") && !request.contains("voicaw"), "{request}");
            assert!(!request.contains("cookie") && !request.contains("authorization"));
        }
        assert_eq!(get("/none"), None);
        assert_eq!(get("/round"), None);
    }

    #[test]
    fn one_that_never_ends_is_given_up() {
        let (address, _asked) = site(|line| {
            let head = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n";
            let long = if line.contains("/long") { MOST_BYTES + 1 } else { MOST_BYTES };
            [head.as_bytes(), &vec![7; long]].concat()
        });
        let outside = Outside::made(true).unwrap();
        let get = |path: &str| network().block_on(outside.picture(&format!("{address}{path}")));
        assert_eq!(get("/long"), None);
        assert_eq!(get("/just").map(|file| file.len()), Some(MOST_BYTES));
    }

    #[test]
    fn this_computer_is_never_asked() {
        let (address, asked) = site(|_| found(b"a secret"));
        let outside = Outside::new().unwrap();
        let port = address.rsplit(':').next().unwrap();
        for host in ["127.0.0.1", "localhost", "[::ffff:127.0.0.1]"] {
            for scheme in ["http", "https"] {
                let link = format!("{scheme}://{host}:{port}/a.png");
                assert_eq!(network().block_on(outside.picture(&link)), None, "{link}");
            }
        }
        assert!(asked.try_recv().is_err());
    }
}
