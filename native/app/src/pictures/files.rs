//! Pictures as files: each fetched once, and kept for a while in case it's looked at again.
//! Never on the disk: what was looked at in an encrypted chat would be told by it.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use futures::FutureExt;
use futures::future::{Shared, WeakShared};
use gpui::{App, AsyncApp, Global, Task};
use voicaw_client::attachment::{Address, Shown, Store, Stored, shown_here};
use voicaw_client::chat::Attached;
use voicaw_client::outside::Outside;

/// Of all that are kept.
const MOST_BYTES: usize = 64 * 1024 * 1024;

/// Where one is.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// On another site, which learns who looks.
    Site(String),
    /// Likewise, chosen among a site's own: Settings has them apart.
    Gif(String),
    /// Among the server's files.
    Stored(Stored),
}

impl Source {
    /// What it's kept as. What was opened never passes for what's stored there.
    fn name(&self) -> String {
        match self {
            Self::Site(address) | Self::Gif(address) => address.clone(),
            Self::Stored(Stored::Plain(address)) => format!("plain {address}"),
            Self::Stored(Stored::File(of)) => format!("file {} {}", of.url, of.key),
            Self::Stored(Stored::Small(of)) => format!("small {} {}", of.url, of.key),
        }
    }

    pub fn is_same(&self, other: &Self) -> bool {
        self.name() == other.name()
    }

    /// Asked of another site.
    pub fn is_outside(&self) -> bool {
        !matches!(self, Self::Stored(_))
    }

    /// What can be had if it can't: the picture itself.
    pub fn instead(&self) -> Option<Self> {
        match self {
            Self::Stored(Stored::Small(of)) if of.kind.starts_with("image/") => {
                Some(Self::Stored(Stored::File(of.clone())))
            }
            _ => None,
        }
    }

    async fn fetch(self) -> File {
        // Made here, as they read the system's certificates.
        static OUTSIDE: OnceLock<Option<Outside>> = OnceLock::new();
        let file = match self {
            Self::Site(from) | Self::Gif(from) => {
                OUTSIDE.get_or_init(Outside::new).as_ref()?.picture(&from).await?
            }
            Self::Stored(stored) => Store::get()?.whole(stored).await.ok()?,
        };
        Some(Arc::new(file))
    }
}

type File = Option<Arc<Vec<u8>>>;
pub type Coming = Shared<Task<File>>;

#[derive(Default)]
struct Files {
    kept: HashMap<String, (Arc<Vec<u8>>, u64)>,
    bytes: usize,
    /// Those that are fetched just now, for as long as somebody waits.
    coming: HashMap<String, WeakShared<Task<File>>>,
    /// Goes up with every use, to know which wasn't for longest.
    uses: u64,
    /// What somebody asked to see although it doesn't load by itself.
    wanted: HashSet<String>,
}

impl Global for Files {}

impl Files {
    fn take(&mut self, address: &str) -> File {
        self.uses += 1;
        let (file, used) = self.kept.get_mut(address)?;
        *used = self.uses;
        Some(file.clone())
    }

    fn keep(&mut self, address: String, file: Arc<Vec<u8>>, most: usize) {
        self.uses += 1;
        self.bytes += file.len();
        if let Some((before, _)) = self.kept.insert(address, (file, self.uses)) {
            self.bytes -= before.len();
        }
        while self.bytes > most {
            let oldest = self.kept.iter().min_by_key(|(_, (_, used))| *used);
            let Some(oldest) = oldest.map(|(address, _)| address.clone()) else { return };
            if let Some((file, _)) = self.kept.remove(&oldest) {
                self.bytes -= file.len();
            }
        }
    }
}

/// The file there. It isn't fetched any more once nobody has what this gives.
pub fn file(from: &Source, cx: &mut App) -> Coming {
    let address = &*from.name();
    let files = cx.default_global::<Files>();
    if let Some(file) = files.take(address) {
        return Task::ready(Some(file)).shared();
    }
    if let Some(coming) = files.coming.get(address).and_then(WeakShared::upgrade) {
        return coming;
    }
    let (wanted, from) = (address.to_owned(), from.clone());
    let coming = cx
        .spawn(async move |cx| {
            let file = cx.background_executor().spawn(from.fetch()).await;
            cx.update(|cx| {
                let files = cx.default_global::<Files>();
                files.coming.remove(&wanted);
                if let Some(file) = &file {
                    files.keep(wanted, file.clone(), MOST_BYTES);
                }
            });
            file
        })
        .shared();
    let files = cx.default_global::<Files>();
    files.coming.retain(|_, coming| coming.upgrade().is_some());
    files.coming.extend(coming.downgrade().map(|coming| (address.to_owned(), coming)));
    coming
}

/// One that's here already.
pub fn keep(from: &Source, file: Vec<u8>, cx: &mut App) {
    cx.default_global::<Files>().keep(from.name(), Arc::new(file), MOST_BYTES);
}

/// Files that were just sent: what's shown of them is here, so it isn't fetched. `sent`: with their addresses.
pub async fn keep_sent(sent: Vec<(Attached, Arc<str>)>, cx: &mut AsyncApp) {
    for (file, address) in sent {
        let Some(of) = Address::read(&address).map(Arc::new) else { continue };
        let (stored, from) = match shown_here(file.address(), &file.name) {
            _ if of.poster.is_some() => (Stored::Small(of), Stored::Small(file.address().into())),
            Shown::Picture(here) | Shown::Voice(here) => (Stored::File(of), Stored::File(here)),
            _ => continue,
        };
        let coming = cx.update(|cx| self::file(&Source::Stored(from), cx));
        if let Some(bytes) = coming.await {
            cx.update(|cx| {
                let files = cx.default_global::<Files>();
                files.keep(Source::Stored(stored).name(), bytes, MOST_BYTES);
            });
        }
    }
}

/// Somebody wants to see it, whatever Settings says: until the app's closed.
pub fn want(it: &Source, cx: &mut App) {
    cx.default_global::<Files>().wanted.insert(it.name());
}

pub fn is_wanted(it: &Source, cx: &App) -> bool {
    cx.try_global::<Files>().is_some_and(|files| files.wanted.contains(&it.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_not_looked_at_for_longest_go_first() {
        let mut files = Files::default();
        for name in ["a", "b", "c"] {
            files.keep(name.into(), Arc::new(vec![0; 10]), 30);
        }
        assert!(files.take("a").is_some());
        files.keep("d".into(), Arc::new(vec![0; 10]), 30);
        assert!(files.take("b").is_none());
        // The same again isn't another.
        files.keep("d".into(), Arc::new(vec![0; 10]), 30);
        assert_eq!((files.bytes, files.kept.len()), (30, 3));
        // One that's too large by itself isn't kept.
        files.keep("e".into(), Arc::new(vec![0; 31]), 30);
        assert_eq!((files.bytes, files.kept.len()), (0, 0));
    }
}
