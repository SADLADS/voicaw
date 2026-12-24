//! What a helper may take: past it, it ends.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;
use std::{process, thread};

/// All of this process's memory, in bytes.
#[cfg(unix)]
pub fn limit_memory(bytes: usize) -> std::io::Result<()> {
    use rustix::process::{Resource, Rlimit, setrlimit};
    let most = Some(bytes as u64);
    Ok(setrlimit(Resource::As, Rlimit { current: most, maximum: most })?)
}

/// All of this process's memory, in bytes.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn limit_memory(bytes: usize) -> std::io::Result<()> {
    use windows::Win32::System::JobObjects::*;
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut limits =
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION { ProcessMemoryLimit: bytes, ..Default::default() };
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    // SAFETY: the job is a handle we were just given, kept for as long as the process lasts, and the
    // limits are read during the call only, at the size we say.
    unsafe {
        let job = CreateJobObjectW(None, None)?;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )?;
        AssignProcessToJobObject(job, GetCurrentProcess())?;
    }
    Ok(())
}

/// Ends the process if one piece of work takes too long.
pub struct Watch(Sender<()>);

impl Watch {
    pub fn new(most: Duration) -> std::io::Result<Self> {
        let (turn, turns) = channel();
        thread::Builder::new().name("watch".into()).spawn(move || {
            // Told when work starts, then when it's done.
            while turns.recv().is_ok() {
                if turns.recv_timeout(most) == Err(RecvTimeoutError::Timeout) {
                    process::exit(1);
                }
            }
        })?;
        Ok(Self(turn))
    }

    pub fn timed<Done>(&self, work: impl FnOnce() -> Done) -> Done {
        let _ = self.0.send(());
        let done = work();
        let _ = self.0.send(());
        done
    }

    /// Inside `timed`: waiting for somebody else doesn't count.
    pub fn resting<Done>(&self, wait: impl FnOnce() -> Done) -> Done {
        let _ = self.0.send(());
        let done = wait();
        let _ = self.0.send(());
        done
    }
}
