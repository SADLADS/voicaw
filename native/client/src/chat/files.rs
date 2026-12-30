//! Files that are attached to what's typed, and go with it (`hooks/useAttachmentDrafts.js`, `utils/attachmentMarkup.js`).
//! They stay on this device until it's sent: until then the text only has their numbers, `![name](attachment:3)`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use regex::{Captures, Regex};
use tokio::sync::watch;

use super::{Chat, Inner, Result, Trouble};
use crate::attachment::{self, Address, Here, Known, NotSent, Source, safe};

/// A file that's attached. Copies are the same.
#[derive(Clone, Debug)]
pub struct Attached {
    /// No other has the same for as long as the app runs.
    pub number: u64,
    pub name: Arc<str>,
    /// Its type.
    pub kind: Arc<str>,
    pub source: Source,
    pub is_spoiler: bool,
    known: watch::Receiver<Option<Known>>,
}

impl PartialEq for Attached {
    fn eq(&self, other: &Self) -> bool {
        (self.number, self.is_spoiler) == (other.number, other.is_spoiler)
    }
}

impl Eq for Attached {}

/// Whoever looks at a file tells here what's found. If they never do, it's sent without that.
pub struct Looking(watch::Sender<Option<Known>>);

impl Looking {
    pub fn found(self, known: Known) {
        self.0.send_replace(Some(known));
    }
}

impl Attached {
    pub fn new(name: &str, kind: &str, source: Source) -> (Self, Looking) {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let (tell, known) = watch::channel(None);
        let (name, kind) = (name.into(), kind.into());
        (Self { number, name, kind, source, is_spoiler: false, known }, Looking(tell))
    }

    /// What's known of it by now.
    pub fn known(&self) -> Option<Known> {
        self.known.borrow().clone()
    }

    /// Waits until it was looked at.
    pub async fn look(&self) -> Known {
        let mut known = self.known.clone();
        let found = known.wait_for(Option::is_some).await;
        found.ok().and_then(|found| found.clone()).unwrap_or_default()
    }

    fn outgoing(&self, known: Known) -> attachment::Outgoing {
        attachment::Outgoing {
            source: self.source.clone(),
            kind: self.kind.to_string(),
            shape: known.shape,
            length: known.length,
            pages: known.pages,
            voice: known.voice,
            is_spoiler: self.is_spoiler,
            small: known.small,
        }
    }

    /// As a message has it until it's sent: with what's known of it by now.
    pub fn address(&self) -> Address {
        let Known { shape, length, pages, small, voice } = self.known().unwrap_or_default();
        let url = format!("attachment:{}", self.number);
        Address {
            poster: small.as_ref().map(|_| format!("{url}:small")),
            url,
            key: String::new(),
            is_plain: false,
            nonce: None,
            kind: safe(&self.kind),
            size: Some(self.source.size()),
            shape,
            is_spoiler: self.is_spoiler,
            pages,
            length,
            voice: voice.map(Some),
            here: Some(Here { file: self.source.clone(), small }),
        }
    }

    /// One as long as it'll get. `store`: where the server's files are.
    fn stand_in(&self, store: &str) -> String {
        let known = self.known().unwrap_or_default();
        let name = format!("{}.bin", "0".repeat(36));
        let url = format!("{}/uploads/{name}", store.trim_end_matches('/'));
        let address = Address {
            url,
            key: "A".repeat(43),
            is_plain: false,
            nonce: Some("A".repeat(16)),
            kind: self.kind.to_string(),
            size: Some(self.source.size()),
            shape: known.shape,
            is_spoiler: self.is_spoiler,
            poster: known.small.map(|_| name),
            pages: known.pages,
            length: known.length,
            voice: known.voice.map(Some),
            here: None,
        };
        address.written()
    }
}

/// `change`: what goes in place of a file, by its number. None: it stays as it is.
fn replaced(text: &str, change: impl Fn(u64, &str) -> Option<String>) -> String {
    static FILE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"!\[((?:\\.|[^\]\\])*)\]\(([^)\s]+)\)").expect("it's a pattern")
    });
    let one = |found: &Captures| {
        let number = found[2].strip_prefix("attachment:").and_then(|it| it.parse().ok());
        number.and_then(|it| change(it, &found[1])).unwrap_or_else(|| found[0].to_owned())
    };
    FILE.replace_all(text, one).into_owned()
}

/// Those that are still in the text: one that's deleted there isn't sent, but comes back if that's undone.
pub fn attached_in(text: &str, files: &[Attached]) -> Vec<Attached> {
    let numbers = Mutex::new(Vec::new());
    replaced(text, |number, _| {
        numbers.lock().unwrap_or_else(PoisonError::into_inner).push(number);
        None
    });
    let numbers = numbers.into_inner().unwrap_or_else(PoisonError::into_inner);
    files.iter().filter(|file| numbers.contains(&file.number)).cloned().collect()
}

/// The text without those that aren't there any more.
pub(super) fn without_lost(text: &str, files: &[Attached]) -> String {
    let is_here = |number| files.iter().any(|file| file.number == number);
    replaced(text, |number, _| (!is_here(number)).then(String::new))
}

/// How long the message will be once its files have their addresses, as the server and today's app count.
pub fn length_with(text: &str, files: &[Attached], store: &str) -> usize {
    let address = |number, name: &str| {
        let file = files.iter().find(|file| file.number == number)?;
        Some(format!("![{name}]({})", file.stand_in(store)))
    };
    replaced(text, address).encode_utf16().count()
}

/// The files of a message that's to be sent. What was uploaded isn't again if it has to be sent once more.
#[derive(Debug, Default)]
pub(super) struct Uploads {
    files: Vec<(Attached, OnceLock<Arc<str>>)>,
}

impl Uploads {
    pub fn new(files: &[Attached]) -> Self {
        Self { files: files.iter().map(|file| (file.clone(), OnceLock::new())).collect() }
    }

    /// As it's sent. None until all are uploaded.
    pub fn sent_text(&self, text: &str) -> Option<String> {
        if self.files.iter().any(|(_, address)| address.get().is_none()) {
            return None;
        }
        Some(replaced(text, |number, name| {
            let (_, address) = self.files.iter().find(|(file, _)| file.number == number)?;
            Some(format!("![{name}]({})", address.get()?))
        }))
    }

    /// Those that have been, and where.
    pub fn done(&self) -> Vec<(Attached, Arc<str>)> {
        let done = self.files.iter();
        done.filter_map(|(file, address)| Some((file.clone(), address.get()?.clone()))).collect()
    }
}

/// By their numbers: how many bytes have gone, and of how many.
type Sent = HashMap<u64, (u64, u64)>;

/// How far what's being uploaded is, by chat.
pub(super) struct Going {
    chats: Mutex<HashMap<String, Sent>>,
    changed: watch::Sender<()>,
}

impl Default for Going {
    fn default() -> Self {
        Self { chats: Mutex::default(), changed: watch::channel(()).0 }
    }
}

impl Going {
    fn change(&self, chat: &str, change: impl FnOnce(&mut Sent)) {
        let mut chats = self.chats.lock().unwrap_or_else(PoisonError::into_inner);
        let files = chats.entry(chat.to_owned()).or_default();
        change(files);
        if files.is_empty() {
            chats.remove(chat);
        }
        drop(chats);
        self.changed.send_replace(());
    }
}

/// Those of one message, until they're all there or it failed.
struct Uploading<'a> {
    inner: &'a Inner,
    chat: String,
    files: Vec<u64>,
}

impl Drop for Uploading<'_> {
    fn drop(&mut self) {
        self.inner.going.change(&self.chat, |files| {
            files.retain(|number, _| !self.files.contains(number));
        });
    }
}

impl Chat {
    /// What's attached to what's typed here.
    pub fn files(&self) -> Vec<Attached> {
        let files = self.chats.0.files.lock().unwrap_or_else(PoisonError::into_inner);
        files.get(&self.id()).cloned().unwrap_or_default()
    }

    /// Like what's typed: only in memory, until it's sent or somebody logs out.
    pub fn keep_files(&self, all: Vec<Attached>) {
        let mut files = self.chats.0.files.lock().unwrap_or_else(PoisonError::into_inner);
        if all.is_empty() {
            files.remove(&self.id());
        } else {
            files.insert(self.id(), all);
        }
    }

    /// How far what's being uploaded for this chat is, in percent. None if nothing is.
    pub fn uploaded(&self) -> Option<u8> {
        let chats = self.chats.0.going.chats.lock().unwrap_or_else(PoisonError::into_inner);
        let files = chats.get(&self.id())?.values();
        let (sent, all) = files.fold((0, 0), |sum, file| (sum.0 + file.0, sum.1 + file.1));
        // Something's seen from the start.
        Some(((sent as f64 / all.max(1) as f64 * 100.).round() as u8).clamp(1, 100))
    }

    /// Tells whenever that's changed, here or in another chat.
    pub fn uploaded_changes(&self) -> watch::Receiver<()> {
        self.chats.0.going.changed.subscribe()
    }

    /// All of them, at once. The first that fails stops the others.
    pub(super) async fn upload(&self, uploads: &Uploads) -> Result<()> {
        let left = || uploads.files.iter().filter(|(_, address)| address.get().is_none());
        if left().next().is_none() {
            return Ok(());
        }
        let inner = &*self.chats.0;
        let files = left().map(|(file, _)| file.number).collect();
        let here = Uploading { inner, chat: self.id(), files };
        inner.going.change(&here.chat, |files| {
            files.extend(left().map(|(file, _)| {
                (file.number, (0, file.outgoing(Known::default()).stored_size()))
            }));
        });
        let each = left().map(|(file, address)| {
            let chat = &here.chat;
            async move {
                let outgoing = file.outgoing(file.look().await);
                let (tell, mut told) = watch::channel(0);
                let mut sending = std::pin::pin!(outgoing.send(&inner.server, tell));
                let sent = loop {
                    tokio::select! {
                        sent = &mut sending => break sent,
                        Ok(()) = told.changed() => {
                            let sent = *told.borrow_and_update();
                            inner.going.change(chat, |files| {
                                if let Some(file) = files.get_mut(&file.number) {
                                    file.0 = sent;
                                }
                            });
                        }
                    }
                };
                let sent = sent.map_err(|why| match why {
                    NotSent::Server(failure) => Trouble::Server(failure),
                    NotSent::Store(status) => Trouble::NotUploaded(status),
                    NotSent::File => Trouble::NotUploaded(None),
                })?;
                let _ = address.set(sent.into());
                Ok(())
            }
        });
        futures::future::try_join_all(each).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> Attached {
        Attached::new(name, "image/png", Source::memory(*b"png")).0
    }

    #[test]
    fn a_text_names_its_files() {
        let (one, two) = (file("a"), file("b"));
        let here = |file: &Attached| format!("![{}](attachment:{})", file.name, file.number);
        let text = format!("x {} ![c](https://e.com/c) {}", here(&one), here(&two));
        let both = [one.clone(), two.clone()];
        assert_eq!(attached_in(&text, &both), both);
        assert_eq!(attached_in(&here(&two), &both), both[1..]);
        assert!(attached_in("nothing", &both).is_empty());
        let kept = format!("x {} ![c](https://e.com/c) ", here(&one));
        assert_eq!(without_lost(&text, &both[..1]), kept);
        // A name may have brackets of its own.
        let odd = format!(r"![a \[b\]](attachment:{})", one.number);
        assert_eq!(attached_in(&odd, &both), both[..1]);
    }

    #[test]
    fn its_length_is_known_before_its_uploaded() {
        let (mut file, looking) = Attached::new("a", "image/png", Source::memory(*b"png"));
        file.is_spoiler = true;
        let small = Some(Arc::from(*b"small"));
        looking.found(Known { shape: Some((30, 20)), small, ..Known::default() });
        let text = format!("🐴 ![a](attachment:{})", file.number);
        let address = "https://files.test/uploads/01234567-89ab-cdef-0123-456789abcdef.bin#v=2\
            &k=0123456789012345678901234567890123456789012&t=image%2Fpng&s=3&n=0123456789abcdef\
            &w=30&h=20&p=01234567-89ab-cdef-0123-456789abcdef.bin&sp=1";
        let sent = format!("🐴 ![a]({address})");
        assert_eq!(length_with(&text, &[file], "https://files.test/"), sent.encode_utf16().count());
    }

    #[test]
    fn it_can_be_looked_at_before_its_sent() {
        use crate::attachment::{Shown, Store, Stored, shown_here, wanted};
        use crate::server::wait_for;

        let (file, looking) = Attached::new("a.png", "image/png", Source::memory(*b"all of it"));
        let Shown::Picture(of) = shown_here(file.address(), &file.name) else { panic!() };
        assert!(of.poster.is_none());
        looking.found(Known { small: Some(Arc::from(*b"small")), ..Known::default() });
        let of = Arc::new(file.address());
        let store = Store::get().unwrap();
        let whole = |stored| wait_for(store.whole(stored)).unwrap();
        assert!(of.poster.is_some() && whole(Stored::Small(of.clone())) == b"small");
        assert_eq!(whole(Stored::File(of.clone())), b"all of it");
        let mut read = Vec::new();
        let (_wanted, want) = wanted();
        store.stream(&of, &want).unwrap().read_to_end(&mut read).unwrap();
        assert_eq!(read, b"all of it");
        let to = std::env::temp_dir().join(format!("voicaw-here-{}", std::process::id()));
        wait_for(store.save(of, to.clone(), watch::channel(0.).0)).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"all of it");
        std::fs::remove_file(to).unwrap();
        // What could hold a program isn't shown as what it says.
        let drawing = Attached::new("a.svg", "image/svg+xml", Source::memory(*b"<svg/>")).0;
        assert!(matches!(shown_here(drawing.address(), "a.svg"), Shown::File(_)));
    }

    #[test]
    fn it_has_its_addresses_once_all_are_there() {
        let files = [file("a"), file("b")];
        let uploads = Uploads::new(&files);
        let [one, two] = files.each_ref().map(|it| it.number);
        let text = format!("![a](attachment:{one}) and ![b](attachment:{two})");
        uploads.files[0].1.set("x#1".into()).unwrap();
        assert_eq!((uploads.sent_text(&text), uploads.done().len()), (None, 1));
        uploads.files[1].1.set("x#2".into()).unwrap();
        assert_eq!(uploads.sent_text(&text).unwrap(), "![a](x#1) and ![b](x#2)");
        assert_eq!(Uploads::new(&[]).sent_text("as it is").unwrap(), "as it is");
    }
}
