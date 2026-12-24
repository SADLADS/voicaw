//! What one PDF may take: past it, the process ends.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;
use std::{process, thread};

/// All of the process's memory. A page's biggest pictures need a few hundred MB.
const MEMORY: usize = 2 << 30;
/// For opening it, or drawing one part of a page.
const TIME: Duration = Duration::from_secs(20);

#[cfg(unix)]
pub(crate) fn limit_memory() -> std::io::Result<()> {
    use rustix::process::{Resource, Rlimit, setrlimit};
    let most = Some(MEMORY as u64);
    Ok(setrlimit(Resource::As, Rlimit { current: most, maximum: most })?)
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn limit_memory() -> std::io::Result<()> {
    use windows::Win32::System::JobObjects::*;
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut limits =
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION { ProcessMemoryLimit: MEMORY, ..Default::default() };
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
pub(crate) struct Watch(Sender<()>);

impl Watch {
    pub(crate) fn new() -> std::io::Result<Self> {
        let (turn, turns) = channel();
        thread::Builder::new().name("watch".into()).spawn(move || {
            // Told when work starts, then when it's done.
            while turns.recv().is_ok() {
                if turns.recv_timeout(TIME) == Err(RecvTimeoutError::Timeout) {
                    process::exit(1);
                }
            }
        })?;
        Ok(Self(turn))
    }

    pub(crate) fn timed<Done>(&self, work: impl FnOnce() -> Done) -> Done {
        let _ = self.0.send(());
        let done = work();
        let _ = self.0.send(());
        done
    }
}
