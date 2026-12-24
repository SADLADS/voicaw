//! The tray and the taskbar on Windows: an icon that sends messages to a window nobody sees.

// Every call to Windows here: the handles are the thread's own, and what they point at outlives the call.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    ITaskbarList3, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
    TaskbarList,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics, HICON, HMENU,
    KillTimer, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SM_CXSMICON, SetForegroundWindow, SetMenuDefaultItem, SetTimer,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WINDOW_EX_STYLE, WM_APP,
    WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::{Asked, Command, OnAsked, SystemWindow, Unread, Words};
use crate::icon::{dot, icon};
use crate::{App, Picture};

/// There's a command.
const COMMAND: u32 = WM_APP;
/// Something was done with the icon.
const ICON: u32 = WM_APP + 1;
/// `NIN_SELECT` with the keyboard.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const OPEN: usize = 1;
const QUIT: usize = 2;
/// A new window's button isn't on the taskbar at once, and only the window itself is told when it is: its
/// mark is put on a few times.
const MARKS: u32 = 4;
const MARK_AGAIN_MS: u32 = 700;

pub(super) struct Commands {
    commands: Sender<Command>,
    window: isize,
    thread: Option<JoinHandle<()>>,
}

impl Commands {
    fn wake(&self, message: u32) {
        let window = HWND(self.window as *mut _);
        // Fails only when it's gone, which it isn't before this is.
        let _ = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
    }

    pub(super) fn send(&self, command: Command) {
        let _ = self.commands.send(command);
        self.wake(COMMAND);
    }
}

impl Drop for Commands {
    fn drop(&mut self) {
        self.wake(WM_CLOSE);
        // An icon whose program ended first stays there until it's pointed at.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) fn start(app: App, words: Words, asked: OnAsked) -> io::Result<Commands> {
    let (commands, received) = channel();
    let (ready, window) = sync_channel(1);
    let thread = thread::Builder::new().name("tray".into()).spawn(move || {
        let made = make(app, words, received, asked);
        let there = made.is_ok();
        let _ = ready.send(made.map(|window| window.0 as isize));
        if !there {
            return;
        }
        let mut message = MSG::default();
        // Until PostQuitMessage.
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            unsafe { DispatchMessageW(&message) };
        }
    })?;
    let window = window.recv().map_err(io::Error::other)?.map_err(io::Error::other)?;
    Ok(Commands { commands, window, thread: Some(thread) })
}

struct Tray {
    window: HWND,
    commands: Receiver<Command>,
    asked: OnAsked,
    words: Words,
    unread: Unread,
    icon: Icon,
    dot: Icon,
    taskbar: Option<ITaskbarList3>,
    app_window: Option<HWND>,
    marks: u32,
    /// What Windows sends when its taskbar has started again, without any icons.
    taskbar_created: u32,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

fn make(app: App, words: Words, commands: Receiver<Command>, asked: OnAsked) -> Result<HWND> {
    // Fails only where it's been done.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let program = unsafe { GetModuleHandleW(None) }?;
    let class = w!("voicaw.tray");
    let about = WNDCLASSW {
        lpfnWndProc: Some(received),
        hInstance: program.into(),
        lpszClassName: class,
        ..Default::default()
    };
    unsafe { RegisterClassW(&about) };
    // Not a message-only one: those aren't told when the taskbar starts again.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            &HSTRING::from(&app.name),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(program.into()),
            None,
        )
    }?;
    let taskbar: Option<ITaskbarList3> =
        unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }.ok();
    let tray = Tray {
        window,
        commands,
        asked,
        words,
        unread: Unread { label: app.name, ..Unread::default() },
        icon: Icon::new(&icon(tray_size(), false))?,
        dot: Icon::new(&dot(16))?,
        taskbar,
        app_window: None,
        marks: 0,
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
    };
    tray.add();
    TRAY.set(Some(tray));
    Ok(window)
}

/// An icon's side in the tray, on this screen.
fn tray_size() -> u32 {
    unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32
}

struct Icon(HICON);

impl Icon {
    fn new(picture: &Picture) -> Result<Self> {
        let mut colours = picture.pixels.clone();
        // Blue first.
        colours.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        // Not used where the colours say how solid they are, but it has to be there: rows of whole 16 bits.
        let mask = vec![0; (picture.width.div_ceil(16) * 2 * picture.height) as usize];
        let (width, height) = (picture.width as i32, picture.height as i32);
        unsafe { CreateIcon(None, width, height, 1, 32, mask.as_ptr(), colours.as_ptr()) }.map(Self)
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

impl Tray {
    fn about(&self) -> NOTIFYICONDATAW {
        let mut about = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: ICON,
            hIcon: self.icon.0,
            ..Default::default()
        };
        // Its last one stays 0, which ends it.
        let room = about.szTip.len() - 1;
        for (to, from) in about.szTip[..room].iter_mut().zip(self.unread.label.encode_utf16()) {
            *to = from;
        }
        about.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        about
    }

    fn add(&self) {
        let about = self.about();
        // Fails while there's no taskbar, which says when it's there.
        let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &about) };
        let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &about) };
    }

    fn obey(&mut self) {
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Unread(unread) if unread == self.unread => {}
                Command::Unread(unread) => {
                    if unread.dot != self.unread.dot
                        && let Ok(icon) = Icon::new(&icon(tray_size(), unread.dot))
                    {
                        self.icon = icon;
                    }
                    self.unread = unread;
                    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.about()) };
                    self.mark();
                }
                Command::Window(window) => {
                    self.app_window =
                        window.map(|SystemWindow::Windows(window)| HWND(window as *mut _));
                    self.marks = if window.is_some() { MARKS } else { 0 };
                    self.mark();
                    unsafe { SetTimer(Some(self.window), 1, MARK_AGAIN_MS, None) };
                }
            }
        }
    }

    /// The dot on its button in the taskbar.
    fn mark(&self) {
        let (Some(taskbar), Some(window)) = (&self.taskbar, self.app_window) else { return };
        let icon = if self.unread.dot { self.dot.0 } else { HICON::default() };
        let label = HSTRING::from(&self.unread.label);
        // Fails when the window's just been closed, or isn't on the taskbar yet.
        let _ = unsafe { taskbar.SetOverlayIcon(window, icon, &label) };
    }

    fn mark_again(&mut self) {
        self.marks = self.marks.saturating_sub(1);
        self.mark();
        if self.marks == 0 {
            let _ = unsafe { KillTimer(Some(self.window), 1) };
        }
    }
}

/// The menu, and what's chosen in it. It has its own loop of messages, so nothing's borrowed meanwhile.
fn choose(window: HWND, words: &Words, at: POINT) -> Result<Option<Asked>> {
    struct Menu(HMENU);
    impl Drop for Menu {
        fn drop(&mut self) {
            let _ = unsafe { DestroyMenu(self.0) };
        }
    }
    // An ampersand would underline the next letter.
    let text = |words: &str| HSTRING::from(words.replace('&', "&&"));
    let menu = Menu(unsafe { CreatePopupMenu() }?);
    let chosen = unsafe {
        AppendMenuW(menu.0, MF_STRING, OPEN, &text(&words.open))?;
        AppendMenuW(menu.0, MF_SEPARATOR, 0, PCWSTR::null())?;
        AppendMenuW(menu.0, MF_STRING, QUIT, &text(&words.quit))?;
        // What a click on the icon does.
        SetMenuDefaultItem(menu.0, OPEN as u32, 0)?;
        // Or it stays when something else is clicked.
        let _ = SetForegroundWindow(window);
        let how = (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON).0;
        TrackPopupMenuEx(menu.0, how, at.x, at.y, window, None)
    };
    Ok(match chosen.0 as usize {
        OPEN => Some(Asked::Open(None)),
        QUIT => Some(Asked::Quit),
        _ => None,
    })
}

extern "system" fn received(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // None while it's being made, and in the menu's own loop only if it were still borrowed.
    let with = |act: &mut dyn FnMut(&mut Tray)| {
        TRAY.with(|tray| {
            if let Ok(mut tray) = tray.try_borrow_mut()
                && let Some(tray) = tray.as_mut()
            {
                act(tray);
            }
        });
    };
    match message {
        COMMAND => with(&mut Tray::obey),
        WM_TIMER => with(&mut Tray::mark_again),
        ICON => {
            let mut parts = None;
            with(&mut |tray| parts = Some((tray.asked.clone(), tray.words.clone())));
            let Some((asked, words)) = parts else { return LRESULT(0) };
            match l.0 as u32 & 0xffff {
                NIN_SELECT | NIN_KEYSELECT => asked(Asked::Open(None)),
                WM_CONTEXTMENU => {
                    // Two signed halves: screens can be left of the first, or above it.
                    let at = POINT { x: (w.0 as i16).into(), y: ((w.0 >> 16) as i16).into() };
                    if let Ok(Some(choice)) = choose(window, &words, at) {
                        asked(choice);
                    }
                }
                _ => {}
            }
        }
        WM_CLOSE => {
            // The one way it's ended, by `Commands`.
            let _ = unsafe { DestroyWindow(window) };
        }
        WM_DESTROY => {
            with(&mut |tray| {
                let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &tray.about()) };
            });
            drop(TRAY.take());
            unsafe { PostQuitMessage(0) };
        }
        _ => {
            with(&mut |tray| {
                if message == tray.taskbar_created {
                    tray.add();
                }
            });
            return unsafe { DefWindowProcW(window, message, w, l) };
        }
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use windows::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};

    use super::*;

    #[test]
    fn is_in_the_tray_until_its_dropped() -> io::Result<()> {
        let app = App { id: "com.voicaw.test".into(), name: "Voicaw".into() };
        let words = Words { open: "Open".into(), quit: "Quit".into() };
        let tray = start(app, words, Arc::new(|_| {}))?;
        let icon = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: HWND(tray.window as *mut _),
            ..Default::default()
        };
        let there = || unsafe { Shell_NotifyIconGetRect(&icon) }.is_ok();
        assert!(there());
        tray.send(Command::Unread(Unread { count: 2, dot: true, label: "2 unread".repeat(40) }));
        tray.send(Command::Window(None));
        thread::sleep(Duration::from_millis(300));
        assert!(there());
        drop(tray);
        assert!(!there());
        Ok(())
    }
}
