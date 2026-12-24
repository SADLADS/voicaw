//! One app at a time: starting it again asks the one that runs to come forward.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
#[path = "only/linux.rs"]
mod other;
#[cfg(windows)]
#[path = "only/windows.rs"]
mod other;

/// How long another can take to start or end.
const ON_ITS_WAY: Duration = Duration::from_secs(5);

/// While it's kept, no other starts with the same folder.
pub struct Only {
    _lock: File,
    calls: other::Calls,
}

impl Only {
    /// None if there's another already, which has been asked to come forward. `folder` is the app's own.
    pub fn claim(folder: &Path) -> io::Result<Option<Self>> {
        fs::create_dir_all(folder)?;
        let lock = File::create(folder.join("lock"))?;
        let end = Instant::now() + ON_ITS_WAY;
        loop {
            match lock.try_lock() {
                Ok(()) => return Ok(Some(Self { _lock: lock, calls: other::Calls::new(folder)? })),
                // It can't be asked while it's just starting, or on its way out.
                Err(TryLockError::WouldBlock) => {
                    if other::ask(folder).is_ok() || Instant::now() > end {
                        return Ok(None);
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Err(TryLockError::Error(error)) => return Err(error),
            }
        }
    }

    /// `asked` is called on another thread each time another's started: with, on Wayland, what lets the
    /// window come to the front.
    pub fn listen(&self, asked: impl Fn(Option<String>) + Send + Sync + 'static) -> io::Result<()> {
        self.calls.listen(Arc::new(asked))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn the_second_calls_the_first() -> io::Result<()> {
        let folder = std::env::temp_dir().join(format!("voicaw-only-{}", std::process::id()));
        let first = Only::claim(&folder)?;
        let (call, calls) = channel();
        // One that's started before the first listens isn't lost.
        assert!(Only::claim(&folder)?.is_none());
        let listener =
            first.as_ref().map(|only| only.listen(move |_| call.send(()).unwrap_or_default()));
        listener.transpose()?;
        let soon = Duration::from_secs(5);
        assert_eq!(calls.recv_timeout(soon), Ok(()));
        assert!(Only::claim(&folder)?.is_none());
        assert_eq!(calls.recv_timeout(soon), Ok(()));
        // Once the first has ended, the next is.
        let next = thread::spawn({
            let folder = folder.join("other");
            move || {
                let first = Only::claim(&folder)?;
                thread::sleep(Duration::from_millis(100));
                drop(first);
                Only::claim(&folder).map(|only| only.is_some())
            }
        });
        assert!(next.join().is_ok_and(|only| only.is_ok_and(|is| is)));
        fs::remove_dir_all(&folder)
    }
}
