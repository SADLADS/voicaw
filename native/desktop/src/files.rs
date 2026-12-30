//! A file that somebody saved: opened with whatever the system opens those with, or put in the bin. Both wait for the
//! system, so they aren't for the window's thread.

use std::io;
use std::path::Path;

/// Fails if nothing opens it.
#[cfg(target_os = "linux")]
pub fn open(file: &Path) -> io::Result<()> {
    use std::{process::Command, sync::mpsc, thread, time::Duration};

    /// On some desktops it's there for as long as what it opened, so by then that's open.
    const FAILS_WITHIN: Duration = Duration::from_secs(2);

    let mut opener = Command::new("xdg-open").arg(file).spawn()?;
    let (tell, ends) = mpsc::channel();
    // Nobody may be listening any more; it's waited for all the same, or the system keeps it.
    thread::Builder::new().name("opener".into()).spawn(move || tell.send(opener.wait()))?;
    match ends.recv_timeout(FAILS_WITHIN) {
        Ok(status) => match status? {
            status if status.success() => Ok(()),
            status => Err(io::Error::other(status.to_string())),
        },
        Err(_) => Ok(()),
    }
}

/// Fails if there's no bin for it.
#[cfg(target_os = "linux")]
pub fn bin(file: &Path) -> io::Result<()> {
    zbus::block_on(linux::bin(file)).map_err(io::Error::other)
}

#[cfg(target_os = "linux")]
mod linux {
    use std::fs::OpenOptions;
    use std::path::Path;
    use std::time::Duration;

    use zbus::zvariant::Fd;
    use zbus::{Error, Result, connection::Builder, proxy};

    const ANSWERS_WITHIN: Duration = Duration::from_secs(10);

    #[proxy(
        interface = "org.freedesktop.portal.Trash",
        default_service = "org.freedesktop.portal.Desktop",
        default_path = "/org/freedesktop/portal/desktop",
        gen_blocking = false
    )]
    trait Trash {
        /// 1 if it's there now.
        fn trash_file(&self, file: Fd<'_>) -> Result<u32>;
    }

    pub(super) async fn bin(file: &Path) -> Result<()> {
        // It's only for whoever may write to it.
        let file = OpenOptions::new().read(true).write(true).open(file)?;
        let connection = Builder::session()?.method_timeout(ANSWERS_WITHIN).build().await?;
        match TrashProxy::new(&connection).await?.trash_file(Fd::from(&file)).await? {
            1 => Ok(()),
            _ => Err(Error::Failure("it isn't in the bin".into())),
        }
    }
}

/// Fails if nothing opens it.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn open(file: &Path) -> io::Result<()> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};

    let file = HSTRING::from(file);
    // SAFETY: the texts are there until it's back.
    let done = unsafe { ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL) };
    // It says so in what was once a handle.
    if done.0 as isize > 32 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Fails if it can't be put there. A drive without a bin has it gone for good.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn bin(file: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW,
        SHFileOperationW,
    };
    use windows::core::PCWSTR;

    // It's a list, which ends with an empty one.
    let files: Vec<u16> = file.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut asked = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(files.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    // SAFETY: the list and what's asked are there until it's back.
    let failed = unsafe { SHFileOperationW(&raw mut asked) };
    match failed == 0 && !asked.fAnyOperationsAborted.as_bool() {
        true => Ok(()),
        false => Err(io::Error::other(format!("the shell says {failed:#x}"))),
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn one_in_the_bin_is_gone_from_where_it_was() {
        let file = std::env::temp_dir().join(format!("voicaw-bin-{}.txt", std::process::id()));
        std::fs::write(&file, "it").unwrap();
        super::bin(&file).unwrap();
        assert!(!file.exists());
        assert!(super::bin(&file).is_err());
    }
}
