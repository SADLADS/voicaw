//! GIFs to pick from (`services/gifService.js`): Klipy's, asked for through our server, so that Klipy never learns who searches.
//! The pictures themselves come straight from Klipy.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use reqwest::Method;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use url::form_urlencoded::byte_serialize;

use crate::server::{Failure, Server};

pub const COLUMNS: usize = 2;

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Gif {
    pub id: String,
    #[serde(default)]
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// A smaller one.
    pub preview: String,
    #[serde(default)]
    pub preview_width: Option<u32>,
    #[serde(default)]
    pub preview_height: Option<u32>,
}

impl Gif {
    /// As a message (`utils/gifMarkup.js`), which says how large it is before it's there.
    pub fn written(&self) -> String {
        let size = self.width.zip(self.height);
        let size = size.map(|(width, height)| format!("&w={width}&h={height}"));
        format!("![GIF]({}#gif{})", self.url, size.unwrap_or_default())
    }

    /// How high its preview is, for how wide.
    pub fn ratio(&self) -> f32 {
        let part = |it: Option<u32>| it.unwrap_or(1).max(1) as f32;
        part(self.preview_height) / part(self.preview_width)
    }
}

/// Without those that can't be read.
fn readable<'de, D: Deserializer<'de>, T: DeserializeOwned>(from: D) -> Result<Vec<T>, D::Error> {
    let all = Vec::<Value>::deserialize(from)?;
    Ok(all.into_iter().filter_map(|one| serde_json::from_value(one).ok()).collect())
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Page {
    #[serde(deserialize_with = "readable")]
    pub gifs: Vec<Gif>,
    /// The one after it.
    pub next: Option<u32>,
}

#[derive(Deserialize)]
struct Favourites {
    #[serde(deserialize_with = "readable")]
    favorites: Vec<Gif>,
}

/// Each in the column that's shortest so far, so that more can come without moving those above.
pub fn columns(gifs: &[Gif]) -> [Vec<usize>; COLUMNS] {
    let mut columns: [(f32, Vec<usize>); COLUMNS] = Default::default();
    for (index, gif) in gifs.iter().enumerate() {
        let shortest = columns.iter_mut().reduce(|a, b| if b.0 < a.0 { b } else { a });
        if let Some((height, all)) = shortest {
            all.push(index);
            *height += gif.ratio();
        }
    }
    columns.map(|(_, all)| all)
}

struct Inner {
    server: Server,
    /// As they were last known, newest first.
    favourites: Mutex<Vec<Gif>>,
    is_accepted: AtomicBool,
}

/// Those of a server that has them, for whoever's logged in. Copies are the same.
#[derive(Clone)]
pub struct Gifs(Arc<Inner>);

impl Gifs {
    pub fn new(server: &Server) -> Self {
        let (favourites, is_accepted) = Default::default();
        Self(Arc::new(Inner { server: server.clone(), favourites, is_accepted }))
    }

    /// Those that are liked just now, or what's searched for. `page`: from 1.
    pub async fn page(&self, wanted: &str, page: u32) -> Result<Page, Failure> {
        let path = if wanted.is_empty() {
            format!("gifs/trending?page={page}")
        } else {
            let wanted: String = byte_serialize(wanted.as_bytes()).collect();
            format!("gifs/search?q={wanted}&page={page}")
        };
        self.0.server.get(path).send().await
    }

    pub fn favourites(&self) -> Vec<Gif> {
        self.0.favourites.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_favourites(&self, all: Vec<Gif>) {
        *self.0.favourites.lock().unwrap_or_else(PoisonError::into_inner) = all;
    }

    /// Other devices may have changed them.
    pub async fn ask_favourites(&self) -> Result<(), Failure> {
        let all: Favourites = self.0.server.get("gif-favorites").send().await?;
        self.set_favourites(all.favorites);
        Ok(())
    }

    /// Makes it one, or not any more. It's one at once: what this gives saves that, or takes it back.
    pub fn toggle(&self, gif: &Gif) -> impl Future<Output = Result<(), Failure>> + use<> {
        let before = self.favourites();
        let mut now = before.clone();
        now.retain(|one| one.id != gif.id);
        let was_one = now.len() < before.len();
        if !was_one {
            now.insert(0, gif.clone());
        }
        self.set_favourites(now);
        let id: String = byte_serialize(gif.id.as_bytes()).collect();
        let path = format!("gif-favorites/{id}");
        let ask = match was_one {
            true => self.0.server.ask(Method::DELETE, path),
            false => self.0.server.ask(Method::PUT, path).with(&json!({ "gif": gif })),
        };
        let this = self.clone();
        async move {
            let saved = ask.done().await;
            if saved.is_err() {
                this.set_favourites(before);
            }
            saved
        }
    }

    /// Whether they're to be shown although Settings → Privacy says to ask first: until the app's closed.
    pub fn is_accepted(&self) -> bool {
        self.0.is_accepted.load(Ordering::Relaxed)
    }

    pub fn accept(&self) {
        self.0.is_accepted.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attachment::{Shown, shown};

    fn gif(id: &str, width: u32, height: u32) -> Gif {
        let url = format!("https://static.klipy.com/{id}.webp");
        Gif {
            id: id.into(),
            preview: url.clone(),
            url,
            width: Some(width),
            height: Some(height),
            preview_width: Some(width),
            preview_height: Some(height),
            ..Gif::default()
        }
    }

    #[test]
    fn it_says_how_large_it_is() {
        let mut one = gif("a", 498, 374);
        assert_eq!(one.written(), "![GIF](https://static.klipy.com/a.webp#gif&w=498&h=374)");
        one.width = None;
        let written = one.written();
        let address = &written["![GIF](".len()..written.len() - 1];
        assert!(matches!(shown(address, "GIF", None), Shown::Gif(it) if it.width.is_none()));
    }

    #[test]
    fn more_never_move_those_above() {
        let all = [
            gif("a", 100, 100),
            gif("b", 100, 50),
            gif("c", 100, 20),
            gif("d", 100, 90),
            gif("e", 100, 10),
        ];
        assert_eq!(columns(&all), [vec![0, 4], vec![1, 2, 3]]);
        assert_eq!(columns(&all[..3]), [vec![0], vec![1, 2]]);
        assert!(columns(&[]).iter().all(Vec::is_empty));
    }

    #[test]
    fn one_that_cant_be_read_is_left_out() {
        let said = json!({ "gifs": [gif("a", 1, 2), { "id": 7 }, { "id": "b", "url": "u", "preview": "p" }], "next": null });
        let page: Page = serde_json::from_value(said).unwrap();
        assert_eq!(page.gifs.iter().map(|one| &*one.id).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!((page.gifs[1].ratio(), page.next), (1., None));
    }
}
