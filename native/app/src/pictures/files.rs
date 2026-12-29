//! Other sites' pictures, as files: each fetched once, and kept for a while in case it's looked at again.
//! Never on the disk: what was looked at in an encrypted chat would be told by it.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use futures::FutureExt;
use futures::future::{Shared, WeakShared};
use gpui::{App, Global, Task};
use voicaw_client::outside::Outside;

/// Of all that are kept.
const MOST_BYTES: usize = 64 * 1024 * 1024;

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

/// The file at an address. It isn't fetched any more once nobody has what this gives.
pub fn file(address: &str, cx: &mut App) -> Coming {
    let files = cx.default_global::<Files>();
    if let Some(file) = files.take(address) {
        return Task::ready(Some(file)).shared();
    }
    if let Some(coming) = files.coming.get(address).and_then(WeakShared::upgrade) {
        return coming;
    }
    let wanted = address.to_owned();
    let coming = cx
        .spawn(async move |cx| {
            let from = wanted.clone();
            let fetched = cx.background_executor().spawn(async move {
                // Made here, as it reads the system's certificates.
                static OUTSIDE: OnceLock<Option<Outside>> = OnceLock::new();
                OUTSIDE.get_or_init(Outside::new).as_ref()?.picture(&from).await.map(Arc::new)
            });
            let file = fetched.await;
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
pub fn keep(address: &str, file: Vec<u8>, cx: &mut App) {
    cx.default_global::<Files>().keep(address.to_owned(), Arc::new(file), MOST_BYTES);
}

/// Somebody wants to see it, whatever Settings says: until the app's closed.
pub fn want(address: &str, cx: &mut App) {
    cx.default_global::<Files>().wanted.insert(address.to_owned());
}

pub fn is_wanted(address: &str, cx: &App) -> bool {
    cx.try_global::<Files>().is_some_and(|files| files.wanted.contains(address))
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
