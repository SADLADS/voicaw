//! Reading files from other people in a process of its own. One that never finishes, fills the memory or
//! breaks the library reading it ends that process instead of the app, and doesn't get at the app's memory,
//! where the keys are. It's handed over in memory, never written to the disk.

mod limits;
mod talk;

use std::ffi::OsStr;
use std::io::{self, BufReader, BufWriter};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use serde::de::DeserializeOwned;

pub use limits::{Watch, limit_memory};
pub use talk::{hear, say};

/// A running one. Talking to it waits for it, so not on the window's thread.
pub struct Helper {
    process: Process,
    to: BufWriter<ChildStdin>,
    from: BufReader<ChildStdout>,
}

/// Ended with the `Helper`, whatever it's doing.
struct Process(Stopper);

impl Drop for Process {
    fn drop(&mut self) {
        self.0.stop();
        let _ = self.0.child().wait();
    }
}

/// Ends a [`Helper`] from another thread, even while that one waits for it: it gets an error.
#[derive(Clone)]
pub struct Stopper(Arc<Mutex<Child>>);

impl Stopper {
    fn child(&self) -> MutexGuard<'_, Child> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn stop(&self) {
        // Already over is as good.
        let _ = self.child().kill();
    }
}

impl Helper {
    pub fn start(program: &OsStr, arguments: &[&str]) -> io::Result<Self> {
        let mut command = Command::new(program);
        command.args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No black window: `CREATE_NO_WINDOW`.
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn()?;
        let (to, from) = (child.stdin.take(), child.stdout.take());
        let process = Process(Stopper(Arc::new(Mutex::new(child))));
        let (Some(to), Some(from)) = (to, from) else {
            return Err(io::Error::other("no pipes"));
        };
        // A picture is some MB: fewer turns to take. It's the most anyone may ask for, and only quicker.
        #[cfg(target_os = "linux")]
        let _ = rustix::pipe::fcntl_setpipe_size(&from, 1 << 20);
        Ok(Self { process, to: BufWriter::new(to), from: BufReader::new(from) })
    }

    pub fn say(&mut self, message: &impl Serialize, bytes: &[u8]) -> io::Result<()> {
        say(&mut self.to, message, bytes)
    }

    pub fn hear<Message: DeserializeOwned>(&mut self) -> io::Result<(Message, Vec<u8>)> {
        hear(&mut self.from)
    }

    pub fn id(&self) -> u32 {
        self.process.0.child().id()
    }

    pub fn stopper(&self) -> Stopper {
        self.process.0.clone()
    }

    /// For one that also says things without being asked.
    pub fn split(self) -> (Talking, Hearing) {
        (Talking { process: self.process, to: self.to }, Hearing(self.from))
    }
}

/// What's said to a [`Helper`]. It ends with this.
pub struct Talking {
    process: Process,
    to: BufWriter<ChildStdin>,
}

impl Talking {
    pub fn say(&mut self, message: &impl Serialize, bytes: &[u8]) -> io::Result<()> {
        say(&mut self.to, message, bytes)
    }

    pub fn id(&self) -> u32 {
        self.process.0.child().id()
    }
}

/// What a [`Helper`] says, until it's over: an error then.
pub struct Hearing(BufReader<ChildStdout>);

impl Hearing {
    pub fn hear<Message: DeserializeOwned>(&mut self) -> io::Result<(Message, Vec<u8>)> {
        hear(&mut self.0)
    }
}
