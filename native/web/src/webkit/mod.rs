//! The page in WebKitGTK. Its window is a real one, far off the screen: in `GtkOffscreenWindow` WebKit plays nothing at all.
//! An X11 one, on Wayland too (XWayland): there a window can't say where it is.
#![allow(unsafe_code)]

mod library;

use std::cell::{Cell, OnceCell};
use std::ffi::{CStr, CString, c_int, c_uint};
use std::io::{self, stdin, stdout};
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Instant;

use voicaw_helper::{hear, say};

use self::library::{
    CrossingEvent, FocusEvent, KeyEvent, KeyPlace, Library, MouseEvent, Object, Text,
};
use crate::{Ask, Held, Mouse, News, Size, origin};

/// Further than any screen goes.
const OUT_OF_SIGHT: c_int = -20_000;

thread_local! {
    /// GTK calls back with nothing but what it's given, and all on one thread.
    static PAGE: OnceCell<Page> = const { OnceCell::new() };
}

struct Page {
    web: Library,
    view: Object,
    window: Object,
    /// The site it's on.
    origin: String,
    asked: Receiver<Ask>,
    began: Instant,
    /// The newest picture: a cairo surface, its size, and whether it was sent.
    picture: Cell<(Object, c_int, c_int)>,
    is_new: Cell<bool>,
    is_wanted: Cell<bool>,
    is_copying: Cell<bool>,
    /// The mouse button's held.
    is_pressed: Cell<bool>,
}

pub fn serve() -> io::Result<()> {
    let (Ask::Open { address, referer, size }, _) = hear(&mut stdin().lock())? else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    let web = match Library::load() {
        Ok(web) => web,
        Err(why) => {
            return say(&mut stdout().lock(), &News::Unavailable(why.to_string()), &[]);
        }
    };
    // SAFETY: GTK is only used on this thread, and objects are of the kinds that the functions want.
    unsafe {
        (web.gdk_set_allowed_backends)(c"x11".as_ptr());
        if (web.gtk_init_check)(null_mut(), null_mut()) == 0 {
            return say(&mut stdout().lock(), &News::Unavailable("no screen".into()), &[]);
        }
        // How large things are is the app's to say.
        (web.gdk_x11_display_set_window_scale)((web.gdk_display_get_default)(), 1);
        let settings = (web.gtk_settings_get_default)();
        (web.g_object_set)(settings, c"gtk-xft-dpi".as_ptr(), 96 * 1024 as c_int, null_mut::<u8>());

        // Nothing of it is kept.
        let context = (web.webkit_web_context_new_ephemeral)();
        // What the app starts was pressed there, so it may play with its sound at once.
        let nothing: Object = null_mut();
        const ALLOWED: c_int = 0;
        let policies =
            (web.webkit_website_policies_new_with_policies)(c"autoplay".as_ptr(), ALLOWED, nothing);
        let view = (web.g_object_new)(
            (web.webkit_web_view_get_type)(),
            c"web-context".as_ptr(),
            context,
            c"website-policies".as_ptr(),
            policies,
            nothing,
        );
        (web.webkit_settings_set_media_playback_requires_user_gesture)(
            (web.webkit_web_view_get_settings)(view),
            0,
        );
        // A popup: no window manager moves it, or shows it among the open windows.
        let window = (web.gtk_window_new)(1);
        (web.gtk_window_move)(window, OUT_OF_SIGHT, OUT_OF_SIGHT);
        (web.gtk_container_add)(window, view);

        let to_c = |text: &str| CString::new(text).map_err(io::Error::other);
        let request = (web.webkit_uri_request_new)(to_c(&address)?.as_ptr());
        let headers = (web.webkit_uri_request_get_http_headers)(request);
        if !headers.is_null() {
            let referer = to_c(&referer)?;
            (web.soup_message_headers_replace)(headers, c"Referer".as_ptr(), referer.as_ptr());
        }

        let connect = |signal: &CStr, to: Object| {
            (web.g_signal_connect_data)(view, signal.as_ptr(), to, null_mut(), null_mut(), 0);
        };
        connect(c"draw", draw as *const () as Object);
        connect(c"decide-policy", decide as *const () as Object);
        connect(c"enter-fullscreen", enter_full_screen as *const () as Object);
        connect(c"leave-fullscreen", leave_full_screen as *const () as Object);
        connect(c"web-process-terminated", ended as *const () as Object);
        // They'd be windows of their own, out of sight.
        connect(c"context-menu", not_wanted as *const () as Object);
        connect(c"script-dialog", not_wanted as *const () as Object);
        connect(c"query-tooltip", not_wanted as *const () as Object);

        let (wake, main) = (web.g_idle_add_full, web.gtk_main);
        let (load, show) = (web.webkit_web_view_load_request, web.gtk_widget_show_all);
        let (tell, asked) = channel();
        let page = Page {
            web,
            view,
            window,
            origin: origin(&address).into(),
            asked,
            began: Instant::now(),
            picture: Cell::new((null_mut(), 0, 0)),
            is_new: Cell::new(false),
            is_wanted: Cell::new(true),
            is_copying: Cell::new(false),
            is_pressed: Cell::new(false),
        };
        page.resize(size);
        PAGE.with(|it| {
            it.get_or_init(|| page);
        });
        show(window);
        load(view, request);

        thread::spawn(move || {
            while let Ok((ask, _)) = hear::<Ask>(&mut stdin().lock()) {
                if tell.send(ask).is_err() {
                    break;
                }
                // Before drawing, or a busy page would never hear of it.
                wake(0, answer, null_mut(), null_mut());
            }
            // The app's done with it, or gone.
            std::process::exit(0);
        });
        main();
    }
    Ok(())
}

fn with_page(does: impl FnOnce(&Page)) {
    PAGE.with(|page| page.get().map(does));
}

fn tell(news: &News, pixels: &[u8]) {
    if say(&mut stdout().lock(), news, pixels).is_err() {
        // Nobody hears it any more.
        std::process::exit(0);
    }
}

// ---- what GTK calls

unsafe extern "C" fn answer(_: Object) -> c_int {
    with_page(|page| page.asked.try_iter().for_each(|ask| page.answer(ask)));
    // Once is enough.
    0
}

/// In place of the window, the view is drawn into a picture of ours.
unsafe extern "C" fn draw(_: Object, _: Object, _: Object) -> c_int {
    let mut is_done = 0;
    with_page(|page| {
        if !page.is_copying.get() {
            page.copy();
            is_done = 1;
        }
    });
    is_done
}

unsafe extern "C" fn decide(_: Object, decision: Object, kind: c_int, _: Object) -> c_int {
    const GOES: c_int = 0;
    const NEW_WINDOW: c_int = 1;
    if !matches!(kind, GOES | NEW_WINDOW) {
        return 0;
    }
    let mut is_decided = 0;
    with_page(|page| {
        let web = &page.web;
        // SAFETY: it's a navigation's decision, as `kind` says. Its address is copied at once.
        let (address, is_pressed) = unsafe {
            let action = (web.webkit_navigation_policy_decision_get_navigation_action)(decision);
            let request = (web.webkit_navigation_action_get_request)(action);
            let address = CStr::from_ptr((web.webkit_uri_request_get_uri)(request));
            let is_pressed = (web.webkit_navigation_action_is_user_gesture)(action) != 0;
            (address.to_string_lossy().into_owned(), is_pressed)
        };
        if kind == GOES && (origin(&address) == page.origin || !is_pressed) {
            return;
        }
        // SAFETY: as above.
        unsafe { (web.webkit_policy_decision_ignore)(decision) };
        is_decided = 1;
        if is_pressed && (address.starts_with("https://") || address.starts_with("http://")) {
            tell(&News::Link(address), &[]);
        }
    });
    is_decided
}

unsafe extern "C" fn enter_full_screen(_: Object, _: Object) -> c_int {
    tell(&News::FullScreen(true), &[]);
    // Not its window: the app shows it as large.
    1
}

unsafe extern "C" fn leave_full_screen(_: Object, _: Object) -> c_int {
    tell(&News::FullScreen(false), &[]);
    1
}

unsafe extern "C" fn ran(view: Object, result: Object, _: Object) {
    with_page(|page| {
        let web = &page.web;
        let mut answer = String::from("null");
        // SAFETY: a script's result, as this is only given with those. What's made here is let go of here.
        unsafe {
            let mut error = null_mut();
            let value =
                (web.webkit_web_view_evaluate_javascript_finish)(view, result, &raw mut error);
            if !error.is_null() {
                (web.g_error_free)(error);
            }
            if !value.is_null() {
                let json = (web.jsc_value_to_json)(value, 0);
                if !json.is_null() {
                    answer = CStr::from_ptr(json.cast()).to_string_lossy().into_owned();
                    (web.g_free)(json);
                }
                (web.g_object_unref)(value);
            }
        }
        tell(&News::Answer(answer), &[]);
    });
}

unsafe extern "C" fn ended(_: Object, _: c_int, _: Object) {
    std::process::exit(1);
}

unsafe extern "C" fn not_wanted() -> c_int {
    1
}

// SAFETY, of all below: the page's objects live as long as it does, and it's on GTK's thread.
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
            Ask::Focus(is_focused) => self.focus(is_focused),
            Ask::LeaveFullScreen => self.run(c"document.exitFullscreen()", false),
            Ask::Run { script, is_answered } => {
                // One with a 0 in it isn't a script.
                if let Ok(script) = CString::new(script) {
                    self.run(&script, is_answered);
                }
            }
        }
    }

    fn run(&self, script: &CStr, is_answered: bool) {
        let none: Text = std::ptr::null();
        let done = if is_answered { ran as *const () as Object } else { null_mut() };
        unsafe {
            (self.web.webkit_web_view_evaluate_javascript)(
                self.view,
                script.as_ptr(),
                -1,
                none,
                none,
                null_mut(),
                done,
                null_mut(),
            );
        }
    }

    fn resize(&self, size: Size) {
        let (width, height) = (size.width.max(1).into(), size.height.max(1).into());
        unsafe {
            (self.web.webkit_web_view_set_zoom_level)(self.view, size.scale.into());
            (self.web.gtk_widget_set_size_request)(self.view, width, height);
            (self.web.gtk_window_resize)(self.window, width, height);
        }
    }

    fn copy(&self) {
        let web = &self.web;
        unsafe {
            let width = (web.gtk_widget_get_allocated_width)(self.view);
            let height = (web.gtk_widget_get_allocated_height)(self.view);
            let (mut surface, was_wide, was_high) = self.picture.get();
            if (was_wide, was_high) != (width, height) {
                if !surface.is_null() {
                    (web.cairo_surface_destroy)(surface);
                }
                surface = (web.cairo_image_surface_create)(0, width, height);
                self.picture.set((surface, width, height));
            }
            let to = (web.cairo_create)(surface);
            self.is_copying.set(true);
            (web.gtk_widget_draw)(self.view, to);
            self.is_copying.set(false);
            (web.cairo_destroy)(to);
        }
        self.is_new.set(true);
        self.send();
    }

    /// The newest picture, if the app has drawn the one before.
    fn send(&self) {
        if !self.is_new.get() || !self.is_wanted.get() {
            return;
        }
        let (surface, width, height) = self.picture.get();
        let (Ok(wide), Ok(high)) = (u16::try_from(width), u16::try_from(height)) else {
            return;
        };
        let length = usize::from(wide) * usize::from(high) * 4;
        // As long as cairo's rows are: four bytes to a pixel, with nothing between them.
        let pixels = unsafe {
            (self.web.cairo_surface_flush)(surface);
            let data = (self.web.cairo_image_surface_get_data)(surface);
            if data.is_null() || (self.web.cairo_image_surface_get_stride)(surface) != width * 4 {
                return;
            }
            std::slice::from_raw_parts(data, length)
        };
        self.is_new.set(false);
        self.is_wanted.set(false);
        tell(&News::Picture { width: wide, height: high }, pixels);
    }

    // ---- made up events

    fn now(&self) -> u32 {
        // Never 0, which means that it isn't known.
        self.began.elapsed().as_millis() as u32 + 1
    }

    fn devices(&self) -> (Object, Object) {
        let web = &self.web;
        unsafe {
            let seat = (web.gdk_display_get_default_seat)((web.gdk_display_get_default)());
            ((web.gdk_seat_get_pointer)(seat), (web.gdk_seat_get_keyboard)(seat))
        }
    }

    /// An event of `kind`, whose fields `fill` sets, given to the view.
    fn event<Event>(&self, kind: c_int, device: Object, fill: impl FnOnce(&mut Event, Object)) {
        let web = &self.web;
        unsafe {
            let event = (web.gdk_event_new)(kind);
            // The event lets go of it.
            let window = (web.g_object_ref)((web.gtk_widget_get_window)(self.view));
            fill(&mut *event.cast::<Event>(), window);
            (web.gdk_event_set_device)(event, device);
            (web.gtk_widget_event)(self.view, event);
            (web.gdk_event_free)(event);
        }
    }

    fn mouse(&self, what: Mouse, x: f64, y: f64) {
        const HELD: c_uint = 1 << 8;
        let state = if self.is_pressed.get() { HELD } else { 0 };
        self.is_pressed.set(match what {
            Mouse::Pressed => true,
            Mouse::Released => false,
            _ => self.is_pressed.get(),
        });
        let (pointer, _) = self.devices();
        let time = self.now();
        let kind = match what {
            Mouse::Moved => 3,
            Mouse::Pressed => 4,
            Mouse::Released => 7,
            Mouse::Left => {
                return self.event(11, pointer, |event: &mut CrossingEvent, window| {
                    (event.window, event.time, event.x, event.y) = (window, time, x, y);
                    event.state = state;
                });
            }
        };
        self.event(kind, pointer, |event: &mut MouseEvent, window| {
            (event.window, event.time, event.state) = (window, time, state);
            (event.x, event.y, event.x_root, event.y_root) = (x, y, x, y);
            event.button = u32::from(what != Mouse::Moved);
        });
    }

    fn focus(&self, is_focused: bool) {
        if is_focused {
            unsafe { (self.web.gtk_widget_grab_focus)(self.view) };
        }
        let (_, keyboard) = self.devices();
        self.event(12, keyboard, |event: &mut FocusEvent, window| {
            (event.window, event.is_in) = (window, is_focused.into());
        });
    }

    fn key(&self, key: &str, is_down: bool, held: Held) {
        let web = &self.web;
        let Some(value) = self.key_value(key) else { return };
        // The page is told which key it is on the keyboard too.
        let code = unsafe {
            let map = (web.gdk_keymap_get_for_display)((web.gdk_display_get_default)());
            let (mut places, mut count): (*mut KeyPlace, c_int) = (null_mut(), 0);
            let found = (web.gdk_keymap_get_entries_for_keyval)(
                map,
                value,
                &raw mut places,
                &raw mut count,
            );
            let code = if found != 0 && count > 0 { (*places).code } else { 0 };
            (web.g_free)(places.cast());
            code
        };
        let state = u32::from(held.shift) | u32::from(held.control) << 2 | u32::from(held.alt) << 3;
        let (_, keyboard) = self.devices();
        let time = self.now();
        self.event(if is_down { 8 } else { 9 }, keyboard, |event: &mut KeyEvent, window| {
            (event.window, event.time, event.state) = (window, time, state);
            (event.value, event.code) = (value, code as u16);
        });
    }

    /// X's number for one of GPUI's names.
    fn key_value(&self, key: &str) -> Option<c_uint> {
        let mut letters = key.chars();
        if let (Some(letter), None) = (letters.next(), letters.next()) {
            return Some(unsafe { (self.web.gdk_unicode_to_keyval)(letter.into()) });
        }
        let name: String = match key {
            "space" => "space".into(),
            "enter" => "Return".into(),
            "backspace" => "BackSpace".into(),
            "pageup" => "Page_Up".into(),
            "pagedown" => "Page_Down".into(),
            other => {
                let mut letters = other.chars();
                let first = letters.next()?.to_ascii_uppercase();
                [first].into_iter().chain(letters).collect()
            }
        };
        let name = CString::new(name).ok()?;
        const UNKNOWN: c_uint = 0xff_ffff;
        let value = unsafe { (self.web.gdk_keyval_from_name)(name.as_ptr()) };
        (value != UNKNOWN && value != 0).then_some(value)
    }
}
