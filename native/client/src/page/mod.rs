//! Pages that links in somebody's own encrypted messages lead to, for previews of them (`services/linkPreviewService.js`,
//! `electron/pageFetch.js`). This device asks for them itself: our server would learn the link.

mod card;

use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use encoding_rs::{Encoding, UTF_8};
use futures::future::join_all;
use regex::bytes;
use reqwest::Client;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use tokio::time::timeout;
use url::Url;

use crate::encryption::Embed;
use crate::outside;
use crate::server::{heavy, network};

/// As our server's, which does the same for guilds: sites give bots their cards.
const NAME: &str = "Mozilla/5.0 (compatible; VoicawBot/1.0; +https://voicaw.com/)";
const WANTED: &str = "text/html,application/xhtml+xml,image/*,video/*;q=0.8,*/*;q=0.5";
/// For all of it, wherever it leads.
const LASTS: Duration = Duration::from_secs(5);
/// What's after that isn't read.
const MOST_BYTES: usize = 1024 * 1024;
const LONGEST_LINK: usize = 2048;
/// How long, and how many, are remembered.
const KEPT: Duration = Duration::from_secs(60 * 60);
const MOST_KEPT: usize = 200;

/// What was found.
struct Page {
    /// Where, after it was sent on.
    url: Url,
    /// Its type, in small letters.
    kind: String,
    /// If it's one that's read.
    html: Option<String>,
}

#[derive(Default)]
pub(crate) struct Pages {
    client: OnceLock<Option<Client>>,
    /// The oldest first.
    kept: Mutex<Vec<(String, Instant, Option<Embed>)>>,
}

/// Only a test may ask this computer.
const IS_OPEN: bool = cfg!(test);

fn may_be_asked(url: &Url) -> bool {
    IS_OPEN || matches!(url.port_or_known_default(), Some(80 | 443)) && outside::may_be_asked(url)
}

fn text(file: &[u8], charset: Option<&str>) -> String {
    static SAYS: LazyLock<bytes::Regex> = LazyLock::new(|| {
        let pattern = r#"(?i-u)<meta[^>]+charset\s*=\s*["']?([\w-]+)"#;
        bytes::Regex::new(pattern).expect("it's a pattern")
    });
    let says = || {
        let start = &file[..file.len().min(2048)];
        str::from_utf8(SAYS.captures(start)?.get(1)?.as_bytes()).ok()
    };
    let named =
        charset.or_else(says).and_then(|name| Encoding::for_label_no_replacement(name.as_bytes()));
    named.unwrap_or(UTF_8).decode_with_bom_removal(file).0.into_owned()
}

async fn fetch(client: Client, url: Url) -> Option<Page> {
    static CHARSET: LazyLock<regex::Regex> = LazyLock::new(|| {
        let pattern = r#"^\s*(?i:charset)\s*=\s*"?([0-9A-Za-z_.:-]+)"#;
        regex::Regex::new(pattern).expect("it's a pattern")
    });
    let mut answer = client.get(url).header(ACCEPT, WANTED).send().await.ok()?;
    if answer.status() != reqwest::StatusCode::OK {
        return None;
    }
    let says = answer.headers().get(CONTENT_TYPE).and_then(|it| it.to_str().ok());
    let mut says = says.unwrap_or_default().split(';');
    let kind = says.next().unwrap_or_default().trim().to_ascii_lowercase();
    let charset = says.find_map(|one| Some(CHARSET.captures(one)?[1].to_owned()));
    let url = answer.url().clone();
    if !matches!(&*kind, "text/html" | "application/xhtml+xml") {
        return Some(Page { url, kind, html: None });
    }
    let mut file = Vec::new();
    while file.len() < MOST_BYTES
        && let Some(more) = answer.chunk().await.ok()?
    {
        file.extend_from_slice(&more);
    }
    file.truncate(MOST_BYTES);
    let html = heavy(move || text(&file, charset.as_deref())).await;
    Some(Page { url, kind, html: Some(html) })
}

impl Pages {
    fn client(&self) -> Option<Client> {
        // Reads the system's certificates.
        let make = || outside::client(IS_OPEN, NAME, may_be_asked).build().ok();
        self.client.get_or_init(make).clone()
    }

    fn known(&self, link: &str) -> Option<Option<Embed>> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|(_, since, _)| since.elapsed() < KEPT);
        kept.iter().find(|(one, ..)| one == link).map(|(.., embed)| embed.clone())
    }

    async fn preview(&self, link: String) -> Option<Embed> {
        if let Some(known) = self.known(&link) {
            return known;
        }
        let url = Url::parse(&link).ok().filter(|_| link.len() <= LONGEST_LINK);
        let page = match url.filter(may_be_asked).zip(self.client()) {
            Some((url, client)) => {
                // Its clock only runs in there.
                let fetching = async move { timeout(LASTS, fetch(client, url)).await };
                let fetched = network().spawn(fetching).await;
                fetched.ok().and_then(Result::ok).flatten()
            }
            None => None,
        };
        let embed = match page {
            Some(page) => {
                let link = link.clone();
                heavy(move || card::card(&page, &link)).await
            }
            None => None,
        };
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|(one, ..)| *one != link);
        if kept.len() >= MOST_KEPT {
            kept.remove(0);
        }
        kept.push((link, Instant::now(), embed.clone()));
        embed
    }

    /// Those that say something.
    pub async fn previews(&self, links: Vec<String>) -> Vec<Embed> {
        let all = join_all(links.into_iter().map(|link| self.preview(link))).await;
        all.into_iter().flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outside::a_site::site;

    fn page(kind: &str, file: &[u8]) -> Vec<u8> {
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nConnection: close\r\n\r\n");
        [head.as_bytes(), file].concat()
    }

    #[test]
    fn a_page_is_asked_for_once() {
        let (address, asked) = site(|request| {
            match request {
            it if it.contains("/moved") => {
                b"HTTP/1.1 301 Moved\r\nLocation: /page\r\nConnection: close\r\n\r\n".into()
            }
            it if it.contains("/round") => {
                b"HTTP/1.1 301 Moved\r\nLocation: /round\r\nConnection: close\r\n\r\n".into()
            }
            it if it.contains("/page") => {
                page("Text/HTML; charset=\"iso-8859-1\"", b"<title>Caf\xe9</title><meta property=og:image content=a.png>")
            }
            it if it.contains("/told") => {
                page("text/html", b"<meta charset='shift_jis'><title>\x93\xfa\x96{</title>")
            }
            it if it.contains("/cat") => page("image/png", b"not read"),
            it if it.contains("/file") => page("application/zip", b"<title>no</title>"),
            it if it.contains("/long") => {
                let long = [&vec![b' '; MOST_BYTES - 7][..], b"<title>Late</title>"].concat();
                page("text/html", &long)
            }
            _ => b"HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<title>Gone</title>".into(),
        }
        });
        let pages = Pages::default();
        let get = |paths: &[&str]| {
            let links = paths.iter().map(|path| format!("{address}/{path}")).collect();
            // As the window does: not on one of the network's threads.
            futures::executor::block_on(pages.previews(links))
        };
        let moved = &get(&["moved"])[0];
        assert_eq!(
            (moved.title.as_deref(), &*moved.url),
            (Some("Café"), &*format!("{address}/moved"))
        );
        assert_eq!(moved.thumbnail.as_ref().unwrap().url, format!("{address}/a.png"));
        for _ in 0..2 {
            let request = asked.recv().unwrap();
            assert!(request.contains("VoicawBot") && !request.to_lowercase().contains("cookie"));
        }
        let all = ["gone", "told", "cat", "file", "round", "long", "moved"];
        let titles: Vec<_> = get(&all).into_iter().map(|embed| embed.title).collect();
        assert_eq!(titles, [Some("日本".into()), None, Some("Café".into())]);
        let count = asked.try_iter().count();
        assert_eq!(count, 5 + 6, "one goes round, as often as it may");
        assert_eq!(get(&all).len(), 3);
        assert_eq!(asked.try_iter().count(), 0, "those that failed are remembered as well");
    }
}
