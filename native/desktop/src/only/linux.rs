//! A socket in the app's folder, which only its owner can write to.

use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use std::{env, fs, thread};

const MOST: u64 = 1024;
const PATIENCE: Duration = Duration::from_secs(1);

pub(super) struct Calls(UnixListener);

fn socket(folder: &Path) -> PathBuf {
    folder.join("open")
}

impl Calls {
    pub(super) fn new(folder: &Path) -> io::Result<Self> {
        let socket = socket(folder);
        // The last one's: it can't be used again.
        let _ = fs::remove_file(&socket);
        UnixListener::bind(socket).map(Self)
    }

    pub(super) fn listen(
        &self,
        asked: Arc<dyn Fn(Option<String>) + Send + Sync>,
    ) -> io::Result<()> {
        let calls = self.0.try_clone()?;
        let listen = move || {
            for call in calls.incoming().flatten() {
                let mut token = String::new();
                let read = call
                    .set_read_timeout(Some(PATIENCE))
                    .and_then(|()| call.take(MOST).read_to_string(&mut token));
                asked(read.is_ok().then_some(token).filter(|token| !token.is_empty()));
            }
        };
        thread::Builder::new().name("asked to open".into()).spawn(listen)?;
        Ok(())
    }
}

pub(super) fn ask(folder: &Path) -> io::Result<()> {
    let token = env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
    UnixStream::connect(socket(folder))?.write_all(token.as_bytes())
}
