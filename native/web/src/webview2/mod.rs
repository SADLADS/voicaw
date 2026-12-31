//! The page in WebView2, which Windows 11 has, and nearly every Windows 10. It isn't in a window but in a visual
//! that's nowhere on the screen, whose pictures come back.
#![allow(unsafe_code)]

mod keys;
mod pictures;

use std::cell::{Cell, OnceCell, RefCell};
use std::fmt::Debug;
use std::io::{self, stdin, stdout};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use serde_json::{Value, json};
use voicaw_helper::{hear, say};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    ContainsFullScreenElementChangedEventHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DownloadStartingEventHandler, Error,
    ExecuteScriptCompletedHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, ProcessFailedEventHandler, WebResourceRequestedEventHandler,
    take_pwstr,
};
use windows::Graphics::SizeInt32;
use windows::System::DispatcherQueueController;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows::Win32::Foundation::{E_POINTER, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PostMessageW,
    RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WNDCLASSW, WS_POPUP,
};
use windows::core::{BOOL, HSTRING, Interface, PWSTR, w};
use windows_numerics::Vector2;

use self::pictures::Pictures;
use crate::{Ask, Held, Mouse, News, Size, origin};

/// The app asked for something.
const ASKED: u32 = WM_APP;
/// There's another picture.
const DRAWN: u32 = WM_APP + 1;

thread_local! {
    /// Windows calls back with nothing but its window, and all on one thread.
    static PAGE: OnceCell<Page> = const { OnceCell::new() };
}

struct Page {
    /// Never shown: it's what messages come to.
    window: HWND,
    visual: ContainerVisual,
    /// What draws the visual stops with it.
    _compositor: (Compositor, DispatcherQueueController),
    controller: ICoreWebView2Controller,
    view: ICoreWebView2,
    asked: Receiver<Ask>,
    pictures: RefCell<Pictures>,
    is_wanted: Cell<bool>,
    is_pressed: Cell<bool>,
    scale: Cell<f64>,
}

pub fn serve() -> io::Result<()> {
    let (Ask::Open { address, referer, size }, _) = hear(&mut stdin().lock())? else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    let (tell_page, asked) = channel();
    let (page, window) = match begin(&address, &referer, size, asked) {
        Ok(page) => {
            let window = page.window.0 as isize;
            (page, window)
        }
        Err(error) => {
            return say(&mut stdout().lock(), &News::Unavailable(error), &[]);
        }
    };
    PAGE.with(|it| {
        it.get_or_init(|| page);
    });
    thread::spawn(move || {
        while let Ok((ask, _)) = hear::<Ask>(&mut stdin().lock()) {
            if tell_page.send(ask).is_err() {
                break;
            }
            post(window, ASKED);
        }
        // The app's done with it, or gone.
        std::process::exit(0);
    });
    post(window, DRAWN);
    let mut message = MSG::default();
    // SAFETY: an ordinary loop, for the windows of this thread.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

fn post(window: isize, message: u32) {
    // Fails only when it's gone. SAFETY: any thread may, and nothing's pointed to.
    let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0)) };
}

fn tell(news: &News, pixels: &[u8]) {
    if say(&mut stdout().lock(), news, pixels).is_err() {
        // Nobody hears it any more.
        std::process::exit(0);
    }
}

extern "system" fn received(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        ASKED => with_page(|page| page.asked.try_iter().for_each(|ask| page.answer(ask))),
        DRAWN => with_page(Page::send),
        // SAFETY: as it came.
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    LRESULT(0)
}

fn with_page(does: impl FnOnce(&Page)) {
    PAGE.with(|page| page.get().map(does));
}

/// What a function of WebView2's puts somewhere.
fn given<T: Default>(
    give: impl FnOnce(*mut T) -> windows::core::Result<()>,
) -> windows::core::Result<T> {
    let mut thing = T::default();
    give(&mut thing)?;
    Ok(thing)
}

// SAFETY, of all below: it's all on the one thread that WebView2 was started on, and what's pointed to outlives the call.

/// What was being done when it went wrong, and how.
fn during<E: Debug>(what: &str) -> impl Fn(E) -> String + '_ {
    move |error| format!("{what}: {error:?}")
}

fn begin(address: &str, referer: &str, size: Size, asked: Receiver<Ask>) -> Result<Page, String> {
    unsafe {
        // Fails if something set it already.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(during("COM"))?;
        let class = w!("voicaw.web");
        let about =
            WNDCLASSW { lpfnWndProc: Some(received), lpszClassName: class, ..WNDCLASSW::default() };
        RegisterClassW(&about);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            class,
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )
        .map_err(during("a window"))?;
        let environment = environment().map_err(during("WebView2"))?;
        let compositor = compositor().map_err(during("a compositor"))?;
        let visual = compositor.0.CreateContainerVisual().map_err(during("a visual"))?;
        visual.SetSize(area(size)).map_err(during("a visual's size"))?;
        let composed = composed(&environment, window).map_err(during("a view"))?;
        composed.SetRootVisualTarget(&visual).map_err(during("a view in a visual"))?;
        let controller: ICoreWebView2Controller =
            composed.cast().map_err(during("a controller"))?;
        let view = controller.CoreWebView2().map_err(during("a page"))?;
        settle(&controller, &view).map_err(during("settings"))?;
        follow(&view, address, referer).map_err(during("following"))?;

        let to = window.0 as isize;
        let drawn = visual.cast().map_err(during("what's drawn"))?;
        let pictures = Pictures::of(&drawn, pixels(size), move || post(to, DRAWN))?;
        let page = Page {
            window,
            visual,
            _compositor: compositor,
            pictures: RefCell::new(pictures),
            controller,
            view,
            asked,
            is_wanted: Cell::new(true),
            is_pressed: Cell::new(false),
            scale: Cell::new(1.),
        };
        page.resize(size);
        page.controller.SetIsVisible(true).map_err(during("showing it"))?;
        page.view.Navigate(&HSTRING::from(address)).map_err(during("going there"))?;
        Ok(page)
    }
}

/// What draws visuals, which wants a queue on its thread.
unsafe fn compositor() -> windows::core::Result<(Compositor, DispatcherQueueController)> {
    let options = DispatcherQueueOptions {
        dwSize: size_of::<DispatcherQueueOptions>() as u32,
        threadType: DQTYPE_THREAD_CURRENT,
        apartmentType: DQTAT_COM_STA,
    };
    let queue = unsafe { CreateDispatcherQueueController(options) }?;
    Ok((Compositor::new()?, queue))
}

fn area(size: Size) -> Vector2 {
    Vector2 { X: size.width.max(1).into(), Y: size.height.max(1).into() }
}

fn pixels(size: Size) -> SizeInt32 {
    SizeInt32 { Width: size.width.max(1).into(), Height: size.height.max(1).into() }
}

unsafe fn environment() -> Result<ICoreWebView2Environment, Error> {
    let options = CoreWebView2EnvironmentOptions::default();
    unsafe {
        // It goes on drawing where nobody could see it, and what the app starts was pressed there: it may play at once.
        options.set_additional_browser_arguments(
            "--disable-features=CalculateNativeWinOcclusion,msWebOOUI,msPdfOOUI \
             --disable-backgrounding-occluded-windows --disable-renderer-backgrounding \
             --autoplay-policy=no-user-gesture-required"
                .into(),
        );
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    // It wants a folder, although the page keeps nothing. Players share a browser through it.
    let folder = HSTRING::from(std::env::temp_dir().join("voicaw-web").as_path());
    let (tell, made) = channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            CreateCoreWebView2EnvironmentWithOptions(None, &folder, &options, &handler)
                .map_err(Error::WindowsError)
        }),
        Box::new(move |result, environment| {
            result?;
            let _ = tell.send(environment);
            Ok(())
        }),
    )?;
    made.recv().ok().flatten().ok_or_else(|| Error::WindowsError(E_POINTER.into()))
}

unsafe fn composed(
    environment: &ICoreWebView2Environment,
    window: HWND,
) -> Result<ICoreWebView2CompositionController, Error> {
    let environment: ICoreWebView2Environment10 = environment.cast()?;
    let options = unsafe { environment.CreateCoreWebView2ControllerOptions() }?;
    unsafe { options.SetIsInPrivateModeEnabled(true) }?;
    let (tell, made) = channel();
    CreateCoreWebView2CompositionControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            environment
                .CreateCoreWebView2CompositionControllerWithOptions(window, &options, &handler)
                .map_err(Error::WindowsError)
        }),
        Box::new(move |result, controller| {
            result?;
            let _ = tell.send(controller);
            Ok(())
        }),
    )?;
    made.recv().ok().flatten().ok_or_else(|| Error::WindowsError(E_POINTER.into()))
}

/// A page and nothing of a browser round it.
unsafe fn settle(controller: &ICoreWebView2Controller, view: &ICoreWebView2) -> Result<(), Error> {
    unsafe {
        let settings = view.Settings()?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        settings.SetIsWebMessageEnabled(false)?;
        let settings: ICoreWebView2Settings3 = settings.cast()?;
        settings.SetAreBrowserAcceleratorKeysEnabled(false)?;
        let controller: ICoreWebView2Controller3 = controller.cast()?;
        controller.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 0, G: 0, B: 0 })?;
        // How large things are is the app's to say.
        controller.SetShouldDetectMonitorScaleChanges(false)?;
        controller.SetBoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS)?;
    }
    Ok(())
}

/// What becomes of what the page does.
unsafe fn follow(view: &ICoreWebView2, address: &str, referer: &str) -> Result<(), Error> {
    let mut token = 0;
    let site = origin(address).to_owned();
    let elsewhere = |address: String| {
        if address.starts_with("https://") || address.starts_with("http://") {
            tell(&News::Link(address), &[]);
        }
    };
    unsafe {
        let starting =
            move |_: Option<ICoreWebView2>,
                  event: Option<ICoreWebView2NavigationStartingEventArgs>| {
                let Some(event) = event else { return Ok(()) };
                let address = take_pwstr(given::<PWSTR>(|to| event.Uri(to))?);
                let is_pressed = given::<BOOL>(|to| event.IsUserInitiated(to))?.as_bool();
                if is_pressed && origin(&address) != site {
                    event.SetCancel(true)?;
                    elsewhere(address);
                }
                Ok(())
            };
        view.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(starting)),
            &mut token,
        )?;
        let opening =
            move |_: Option<ICoreWebView2>,
                  event: Option<ICoreWebView2NewWindowRequestedEventArgs>| {
                let Some(event) = event else { return Ok(()) };
                event.SetHandled(true)?;
                if given::<BOOL>(|to| event.IsUserInitiated(to))?.as_bool() {
                    elsewhere(take_pwstr(given::<PWSTR>(|to| event.Uri(to))?));
                }
                Ok(())
            };
        view.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(opening)),
            &mut token,
        )?;
        // The page itself is asked for with the Referer.
        let page = address.split(['?', '#']).next().unwrap_or_default();
        view.AddWebResourceRequestedFilter(
            &HSTRING::from(format!("{page}*")),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        )?;
        let referer = HSTRING::from(referer);
        let asking =
            move |_: Option<ICoreWebView2>,
                  event: Option<ICoreWebView2WebResourceRequestedEventArgs>| {
                let Some(event) = event else { return Ok(()) };
                event.Request()?.Headers()?.SetHeader(w!("Referer"), &referer)
            };
        view.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(asking)),
            &mut token,
        )?;
        let full = |view: Option<ICoreWebView2>, _: Option<windows::core::IUnknown>| {
            let Some(view) = view else { return Ok(()) };
            let is_full = given::<BOOL>(|to| view.ContainsFullScreenElement(to))?.as_bool();
            tell(&News::FullScreen(is_full), &[]);
            Ok(())
        };
        view.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(full)),
            &mut token,
        )?;
        let asks = |_: Option<ICoreWebView2>,
                    event: Option<ICoreWebView2PermissionRequestedEventArgs>| {
            event.map_or(Ok(()), |event| event.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY))
        };
        view.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(asks)),
            &mut token,
        )?;
        let failed = |_: Option<ICoreWebView2>,
                      event: Option<ICoreWebView2ProcessFailedEventArgs>| {
            let Some(event) = event else { return Ok(()) };
            // The others come back by themselves.
            let kind = given(|to| event.ProcessFailedKind(to))?;
            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
            {
                std::process::exit(1);
            }
            Ok(())
        };
        view.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(failed)), &mut token)?;
        let saving = |_: Option<ICoreWebView2>,
                      event: Option<ICoreWebView2DownloadStartingEventArgs>| {
            event.map_or(Ok(()), |event| event.SetCancel(true))
        };
        view.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(saving)),
            &mut token,
        )?;
    }
    Ok(())
}

impl Page {
    fn answer(&self, ask: Ask) {
        match ask {
            Ask::Open { .. } => {}
            Ask::Next => {
                self.is_wanted.set(true);
                self.send();
            }
            Ask::Resize(size) => self.resize(size),
            Ask::Mouse { what, x, y } => self.mouse(what, x.into(), y.into()),
            Ask::Key { key, is_down, held } => self.key(&key, is_down, held),
            Ask::Focus(is_focused) => {
                self.debug("Emulation.setFocusEmulationEnabled", &json!({ "enabled": is_focused }));
            }
            Ask::LeaveFullScreen => {
                self.run("document.exitFullscreen()", false);
            }
            Ask::Run { script, is_answered } => self.run(&script, is_answered),
        }
    }

    fn run(&self, script: &str, is_answered: bool) {
        let done = is_answered.then(|| {
            ExecuteScriptCompletedHandler::create(Box::new(|result, answer: String| {
                let answer = if result.is_ok() { answer } else { "null".into() };
                tell(&News::Answer(answer), &[]);
                Ok(())
            }))
        });
        // Fails only when the page is gone, which is heard of.
        let _ = unsafe { self.view.ExecuteScript(&HSTRING::from(script), done.as_ref()) };
    }

    /// What the tools for developers can do: a mouse and keys that the page takes for real ones, which a window that's
    /// never in front wouldn't get.
    fn debug(&self, does: &str, how: &Value) {
        let (does, how) = (HSTRING::from(does), HSTRING::from(how.to_string()));
        // Fails only when the page is gone, which is heard of.
        let _ = unsafe { self.view.CallDevToolsProtocolMethod(&does, &how, None) };
    }

    fn resize(&self, size: Size) {
        let (width, height) = (size.width.max(1).into(), size.height.max(1).into());
        let scale = f64::from(size.scale);
        self.scale.set(scale);
        let inside = RECT { left: 0, top: 0, right: width, bottom: height };
        // Whatever fails keeps its old size.
        unsafe {
            if let Ok(controller) = self.controller.cast::<ICoreWebView2Controller3>() {
                let _ = controller.SetRasterizationScale(scale);
            }
            let _ = self.visual.SetSize(area(size));
            let _ = self.controller.SetBounds(inside);
        }
        let _ = self.pictures.borrow_mut().resize(pixels(size));
    }

    /// The newest picture, if the app has drawn the one before.
    fn send(&self) {
        if !self.is_wanted.get() {
            return;
        }
        match self.pictures.borrow_mut().newest() {
            Ok(Some((pixels, width, height))) => {
                self.is_wanted.set(false);
                tell(&News::Picture { width, height }, &pixels);
            }
            Ok(None) => {}
            // The graphics card's gone, perhaps.
            Err(error) => {
                tell(&News::Unavailable(during("a picture")(error)), &[]);
                std::process::exit(1);
            }
        }
    }

    fn mouse(&self, what: Mouse, x: f64, y: f64) {
        let kind = match what {
            Mouse::Moved | Mouse::Left => "mouseMoved",
            Mouse::Pressed => "mousePressed",
            Mouse::Released => "mouseReleased",
        };
        if what == Mouse::Pressed {
            self.is_pressed.set(true);
        }
        let is_moving = matches!(what, Mouse::Moved | Mouse::Left);
        let button = if is_moving && !self.is_pressed.get() { "none" } else { "left" };
        if what == Mouse::Released {
            self.is_pressed.set(false);
        }
        // Outside it, once the mouse has left.
        let place = |at: f64| if what == Mouse::Left { -1. } else { at / self.scale.get() };
        let how = json!({
            "type": kind, "x": place(x), "y": place(y), "button": button,
            "buttons": u32::from(self.is_pressed.get()), "clickCount": u32::from(!is_moving),
        });
        self.debug("Input.dispatchMouseEvent", &how);
    }

    fn key(&self, name: &str, is_down: bool, held: Held) {
        let Some(key) = keys::key(name, held.shift) else { return };
        let modifiers =
            u32::from(held.alt) | u32::from(held.control) << 1 | u32::from(held.shift) << 3;
        let kind = match (is_down, &key.text) {
            (false, _) => "keyUp",
            (true, Some(_)) => "keyDown",
            (true, None) => "rawKeyDown",
        };
        let mut how = json!({
            "type": kind, "key": key.key, "code": key.code, "modifiers": modifiers,
            "windowsVirtualKeyCode": key.number,
        });
        if let (true, Some(text)) = (is_down, key.text) {
            how["text"] = text.into();
        }
        self.debug("Input.dispatchKeyEvent", &how);
    }
}
