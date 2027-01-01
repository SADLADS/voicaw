//! What an attachment in a message is shown as (`Attachment.jsx`): that's told by its address and name alone.

use std::sync::Arc;

use url::form_urlencoded;

use super::{Address, is_book, is_pdf, is_sound};
use crate::encryption::Media;

/// Larger pictures are files, unless there's a smaller one of it to show.
const MOST_SHOWN: u64 = 50 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Picture(Arc<Address>),
    Video(Arc<Address>),
    Voice(Arc<Address>),
    /// Sent as a file.
    Sound(Arc<Address>),
    Book(Arc<Address>),
    Pdf(Arc<Address>),
    File(Arc<Address>),
    /// From the picker: Klipy's.
    Gif(Media),
    /// Of before files were encrypted.
    Old(Media),
    /// Another site's, whatever it says it is.
    Site(Media),
    /// It isn't known yet where this server's files are, so neither whether it's one.
    Waiting,
    /// One that isn't sent yet.
    Draft,
}

/// `store`: where the server's files are. Only those are opened: any other site would learn who looks at it.
pub fn shown(address: &str, name: &str, store: Option<&str>) -> Shown {
    if address.starts_with("attachment:") {
        return Shown::Draft;
    }
    // What's after `#` is only for who reads the message.
    let (url, about) = address.split_once('#').map_or((address, None), |(url, it)| (url, Some(it)));
    let plain = |width, height| Media { url: url.to_owned(), width, height };
    if let Some(about) = about {
        let about: Vec<_> = form_urlencoded::parse(about.as_bytes()).collect();
        let get = |name: &str| about.iter().find(|(it, _)| it == name).map(|(_, value)| &**value);
        if get("gif").is_some() {
            let side = |name| {
                let digits = |it: &&str| {
                    (1..=5).contains(&it.len()) && it.bytes().all(|byte| byte.is_ascii_digit())
                };
                get(name).filter(digits)?.parse().ok().filter(|side| *side > 0)
            };
            let shape = side("w").zip(side("h"));
            return Shown::Gif(plain(shape.map(|it| it.0), shape.map(|it| it.1)));
        }
    }
    let store = store.map(|store| store.trim_end_matches('/')).filter(|store| !store.is_empty());
    let is_ours = store
        .is_some_and(|store| address.strip_prefix(store).is_some_and(|rest| rest.starts_with('/')));
    let sealed = Address::read(address);
    match sealed {
        Some(_) if store.is_none() => Shown::Waiting,
        None if is_ours => Shown::Old(plain(None, None)),
        Some(sealed) if is_ours => of_kind(Arc::new(sealed), name),
        _ => Shown::Site(plain(None, None)),
    }
}

/// One that isn't sent yet.
pub fn shown_here(it: Address, name: &str) -> Shown {
    of_kind(Arc::new(it), name)
}

fn of_kind(it: Arc<Address>, name: &str) -> Shown {
    let is_large = it.size.is_some_and(|size| size > MOST_SHOWN) && it.poster.is_none();
    match &*it.kind {
        _ if it.voice.is_some() => Shown::Voice(it),
        kind if is_book(kind, name) => Shown::Book(it),
        kind if is_pdf(kind, name) => Shown::Pdf(it),
        kind if kind.starts_with("video/") => Shown::Video(it),
        kind if kind.starts_with("image/") && !is_large => Shown::Picture(it),
        kind if is_sound(kind, name) => Shown::Sound(it),
        _ => Shown::File(it),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STORE: &str = "https://files.test/";

    fn of(about: &str, name: &str) -> Shown {
        shown(&format!("https://files.test/uploads/a.bin#v=1&k=abc&{about}"), name, Some(STORE))
    }

    #[test]
    fn each_is_shown_as_what_it_is() {
        let v2 = |about: &str| {
            let address = format!("https://files.test/a.bin#v=2&k=abc&n=0123456789abcdef&{about}");
            shown(&address, "it", Some(STORE))
        };
        assert!(matches!(of("t=image/png&s=9", "a.png"), Shown::Picture(_)));
        assert!(matches!(of("t=image/png&s=52428801", "a.png"), Shown::File(_)));
        assert!(matches!(of("t=image/png&s=52428801&p=small.bin", "a.png"), Shown::Picture(_)));
        assert!(matches!(of("t=image/svg%2Bxml", "a.svg"), Shown::File(_)));
        assert!(matches!(of("t=video/mp4", "a.mp4"), Shown::Video(_)));
        assert!(matches!(of("t=audio/mpeg", "a.mp3"), Shown::Sound(_)));
        assert!(matches!(of("t=audio/x-ms-wma", "a.wma"), Shown::File(_)));
        assert!(matches!(of("", "a.flac"), Shown::Sound(_)));
        assert!(matches!(of("t=application/pdf", "it"), Shown::Pdf(_)));
        assert!(matches!(of("t=application/octet-stream", "A.PDF"), Shown::Pdf(_)));
        assert!(matches!(of("", "a book.epub"), Shown::Book(_)));
        assert!(matches!(of("t=application/zip", "a.zip"), Shown::File(_)));
        assert!(matches!(v2("s=9&t=audio/webm&vm=1"), Shown::Voice(_)));
    }

    #[test]
    fn only_the_servers_own_files_are_attachments() {
        let sealed = "https://files.test/uploads/a.bin#v=1&k=abc&t=image/png";
        assert_eq!(shown(sealed, "a", None), Shown::Waiting);
        for store in ["https://other.test", "https://files.tes", "https://files.test/up"] {
            assert!(matches!(shown(sealed, "a", Some(store)), Shown::Site(_)), "{store}");
        }
        assert!(matches!(shown("https://files.test/a.png", "a", Some(STORE)), Shown::Old(_)));
        assert!(matches!(shown("https://a.test/a.png", "a", Some(STORE)), Shown::Site(_)));
        assert!(matches!(shown("https://a.test/a.png", "a", None), Shown::Site(_)));
        assert_eq!(shown("attachment:3", "a", Some(STORE)), Shown::Draft);
    }

    #[test]
    fn a_gif_says_how_large_it_is() {
        let shape =
            |about: &str| match shown(&format!("https://klipy.test/a.webp#{about}"), "GIF", None) {
                Shown::Gif(it) if it.url == "https://klipy.test/a.webp" => it.width.zip(it.height),
                other => panic!("{other:?}"),
            };
        assert_eq!(shape("gif&w=498&h=374"), Some((498, 374)));
        for about in ["gif", "gif&w=498", "gif&w=0&h=3", "gif&w=123456&h=3", "gif&w=-1&h=3"] {
            assert_eq!(shape(about), None, "{about}");
        }
    }
}
