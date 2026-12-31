//! WebKitGTK, and what it's made with (GTK 3, GLib, cairo, libsoup), loaded when it's needed. The app isn't linked with it, so
//! it starts as fast, and without it too.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_double, c_int, c_uint, c_void};

pub type Object = *mut c_void;
pub type Text = *const c_char;

macro_rules! functions {
    ({ $($name:ident($($argument:ty),*) $(-> $answer:ty)?;)* } { $($more:ident($($first:ty),*) $(-> $made:ty)?;)* }) => {
        pub struct Library {
            $(pub $name: unsafe extern "C" fn($($argument),*) $(-> $answer)?,)*
            $(pub $more: unsafe extern "C" fn($($first),*, ...) $(-> $made)?,)*
        }

        impl Library {
            pub fn load() -> Result<Self, libloading::Error> {
                // SAFETY: the system's own library. Its functions are declared below as its headers do, and it stays loaded.
                // Those of the libraries it's made with are found through it.
                unsafe {
                    let library = libloading::Library::new("libwebkit2gtk-4.1.so.0")?;
                    let loaded = Self {
                        $($name: *library.get(stringify!($name).as_bytes())?,)*
                        $($more: *library.get(stringify!($more).as_bytes())?,)*
                    };
                    std::mem::forget(library);
                    Ok(loaded)
                }
            }
        }
    };
}

functions! {
    {
    g_free(Object);
    g_idle_add_full(c_int, unsafe extern "C" fn(Object) -> c_int, Object, Object) -> c_uint;
    g_error_free(Object);
    g_object_ref(Object) -> Object;
    g_object_unref(Object);
    g_signal_connect_data(Object, Text, Object, Object, Object, c_int) -> u64;

    gdk_display_get_default() -> Object;
    gdk_display_get_default_seat(Object) -> Object;
    gdk_event_free(Object);
    gdk_event_new(c_int) -> Object;
    gdk_event_set_device(Object, Object);
    gdk_keymap_get_entries_for_keyval(Object, c_uint, *mut *mut KeyPlace, *mut c_int) -> c_int;
    gdk_keymap_get_for_display(Object) -> Object;
    gdk_keyval_from_name(Text) -> c_uint;
    gdk_seat_get_keyboard(Object) -> Object;
    gdk_seat_get_pointer(Object) -> Object;
    gdk_set_allowed_backends(Text);
    gdk_unicode_to_keyval(u32) -> c_uint;
    gdk_x11_display_set_window_scale(Object, c_int);

    gtk_container_add(Object, Object);
    gtk_init_check(Object, Object) -> c_int;
    gtk_main();
    gtk_settings_get_default() -> Object;
    gtk_widget_draw(Object, Object);
    gtk_widget_event(Object, Object) -> c_int;
    gtk_widget_get_allocated_height(Object) -> c_int;
    gtk_widget_get_allocated_width(Object) -> c_int;
    gtk_widget_get_window(Object) -> Object;
    gtk_widget_grab_focus(Object);
    gtk_widget_set_size_request(Object, c_int, c_int);
    gtk_widget_show_all(Object);
    gtk_window_move(Object, c_int, c_int);
    gtk_window_new(c_int) -> Object;
    gtk_window_resize(Object, c_int, c_int);

    cairo_create(Object) -> Object;
    cairo_destroy(Object);
    cairo_image_surface_create(c_int, c_int, c_int) -> Object;
    cairo_image_surface_get_data(Object) -> *const u8;
    cairo_image_surface_get_stride(Object) -> c_int;
    cairo_surface_destroy(Object);
    cairo_surface_flush(Object);

    jsc_value_to_json(Object, c_uint) -> Object;

    soup_message_headers_replace(Object, Text, Text);

    webkit_navigation_action_get_request(Object) -> Object;
    webkit_navigation_action_is_user_gesture(Object) -> c_int;
    webkit_navigation_policy_decision_get_navigation_action(Object) -> Object;
    webkit_policy_decision_ignore(Object);
    webkit_settings_set_media_playback_requires_user_gesture(Object, c_int);
    webkit_uri_request_get_http_headers(Object) -> Object;
    webkit_uri_request_get_uri(Object) -> Text;
    webkit_uri_request_new(Text) -> Object;
    webkit_web_context_new_ephemeral() -> Object;
    webkit_web_view_evaluate_javascript(Object, Text, isize, Text, Text, Object, Object, Object);
    webkit_web_view_evaluate_javascript_finish(Object, Object, *mut Object) -> Object;
    webkit_web_view_get_settings(Object) -> Object;
    webkit_web_view_load_request(Object, Object);
    webkit_web_view_get_type() -> usize;
    webkit_web_view_set_zoom_level(Object, c_double);

    }
    // With as many more as one likes, and a null at the end.
    {
    g_object_new(usize, Text) -> Object;
    g_object_set(Object, Text);
    webkit_website_policies_new_with_policies(Text) -> Object;
    }
}

/// `GdkKeymapKey`.
#[repr(C)]
pub struct KeyPlace {
    pub code: c_uint,
    pub group: c_int,
    pub level: c_int,
}

/// `GdkEventMotion`, up to where it differs from `GdkEventButton`, which has a number in place of `hint`.
#[repr(C)]
pub struct MouseEvent {
    pub kind: c_int,
    pub window: Object,
    pub is_sent: i8,
    pub time: u32,
    pub x: c_double,
    pub y: c_double,
    pub axes: Object,
    pub state: c_uint,
    /// Of a button. 16 bits of it for a motion, which has 0 there.
    pub button: c_uint,
    pub device: Object,
    pub x_root: c_double,
    pub y_root: c_double,
}

/// `GdkEventCrossing`.
#[repr(C)]
pub struct CrossingEvent {
    pub kind: c_int,
    pub window: Object,
    pub is_sent: i8,
    pub subwindow: Object,
    pub time: u32,
    pub x: c_double,
    pub y: c_double,
    pub x_root: c_double,
    pub y_root: c_double,
    pub mode: c_int,
    pub detail: c_int,
    pub focus: c_int,
    pub state: c_uint,
}

/// `GdkEventKey`.
#[repr(C)]
pub struct KeyEvent {
    pub kind: c_int,
    pub window: Object,
    pub is_sent: i8,
    pub time: u32,
    pub state: c_uint,
    pub value: c_uint,
    pub length: c_int,
    pub string: Object,
    pub code: u16,
    pub group: u8,
}

/// `GdkEventFocus`.
#[repr(C)]
pub struct FocusEvent {
    pub kind: c_int,
    pub window: Object,
    pub is_sent: i8,
    pub is_in: i16,
}
