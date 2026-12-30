//! PipeWire, loaded when it's needed. The app isn't linked with it, so it starts without it too. What's below is as its headers
//! have it (0.3 and 1.x have the same).

use std::ffi::{c_char, c_int, c_void};
use std::sync::OnceLock;

use crate::Error;

pub type Object = *mut c_void;
pub type Text = *const c_char;
/// A description of something, in its own format (`pod.rs`).
pub type Pod = *const c_void;

macro_rules! functions {
    ($(#[$about:meta])* $all:ident { $($name:ident($($argument:ty),* $(; $more:tt)?) $(-> $answer:ty)?;)* }) => {
        $(#[$about])*
        pub struct $all {
            $(pub $name: unsafe extern "C" fn($($argument),* $(, $more)?) $(-> $answer)?,)*
        }

        impl $all {
            pub fn load() -> Result<Self, libloading::Error> {
                // SAFETY: the system's own library. Its functions are declared as its headers do, and it stays loaded.
                unsafe {
                    let library = libloading::Library::new("libpipewire-0.3.so.0")?;
                    let loaded = Self {
                        $($name: *library.get(stringify!($name).as_bytes())?,)*
                    };
                    std::mem::forget(library);
                    Ok(loaded)
                }
            }
        }
    };
}
#[cfg(test)]
pub(super) use functions;

functions! {
    Library {
        pw_init(*mut c_int, *mut c_void);

        pw_thread_loop_new(Text, *const c_void) -> Object;
        pw_thread_loop_destroy(Object);
        pw_thread_loop_get_loop(Object) -> Object;
        pw_thread_loop_start(Object) -> c_int;
        pw_thread_loop_stop(Object);
        pw_thread_loop_lock(Object);
        pw_thread_loop_unlock(Object);
        pw_thread_loop_signal(Object, bool);
        pw_thread_loop_timed_wait(Object, c_int) -> c_int;

        pw_context_new(Object, Object, usize) -> Object;
        pw_context_destroy(Object);
        pw_context_connect_fd(Object, c_int, Object, usize) -> Object;
        pw_core_disconnect(Object) -> c_int;
        pw_properties_new(Text; ...) -> Object;

        pw_stream_new(Object, Text, Object) -> Object;
        pw_stream_destroy(Object);
        pw_stream_add_listener(Object, *mut Hook, *const Events, Object);
        pw_stream_connect(Object, u32, u32, u32, *mut Pod, u32) -> c_int;
        pw_stream_update_params(Object, *mut Pod, u32) -> c_int;
        pw_stream_dequeue_buffer(Object) -> *mut Buffer;
        pw_stream_queue_buffer(Object, *mut Buffer) -> c_int;
    }
}

/// The only one there is.
pub fn library() -> Result<&'static Library, Error> {
    static LOADED: OnceLock<Result<Library, String>> = OnceLock::new();
    let loaded = LOADED.get_or_init(|| {
        let library = Library::load().map_err(|error| error.to_string())?;
        // SAFETY: it takes no arguments for none.
        unsafe { (library.pw_init)(std::ptr::null_mut(), std::ptr::null_mut()) };
        Ok(library)
    });
    loaded.as_ref().map_err(|error| Error::Other(error.clone()))
}

/// `struct spa_hook`: PipeWire's own, but whoever listens has to have room for it.
#[repr(C)]
pub struct Hook([*mut c_void; 6]);

impl Hook {
    pub const NEW: Self = Self([std::ptr::null_mut(); 6]);
}

/// `struct pw_stream_events`, those that aren't listened to left out.
#[repr(C)]
pub struct Events {
    pub version: u32,
    pub destroy: Option<unsafe extern "C" fn(Object)>,
    pub state_changed: Option<unsafe extern "C" fn(Object, c_int, c_int, Text)>,
    pub control_info: Option<unsafe extern "C" fn()>,
    pub io_changed: Option<unsafe extern "C" fn()>,
    pub param_changed: Option<unsafe extern "C" fn(Object, u32, Pod)>,
    pub add_buffer: Option<unsafe extern "C" fn(Object, *mut Buffer)>,
    pub remove_buffer: Option<unsafe extern "C" fn(Object, *mut Buffer)>,
    pub process: Option<unsafe extern "C" fn(Object)>,
    pub drained: Option<unsafe extern "C" fn()>,
    pub command: Option<unsafe extern "C" fn()>,
    pub trigger_done: Option<unsafe extern "C" fn()>,
}

impl Events {
    pub const NONE: Self = Self {
        version: 2,
        destroy: None,
        state_changed: None,
        control_info: None,
        io_changed: None,
        param_changed: None,
        add_buffer: None,
        remove_buffer: None,
        process: None,
        drained: None,
        command: None,
        trigger_done: None,
    };
}

/// `struct pw_buffer`, as far as it's looked at.
#[repr(C)]
pub struct Buffer {
    pub buffer: *const Contents,
}

/// `struct spa_buffer`.
#[repr(C)]
pub struct Contents {
    pub metas: u32,
    pub datas: u32,
    pub meta: *const Meta,
    pub data: *const Data,
}

/// `struct spa_meta`: something about the picture.
#[repr(C)]
pub struct Meta {
    pub kind: u32,
    pub size: u32,
    pub data: *const c_void,
}

/// `struct spa_data`.
#[repr(C)]
pub struct Data {
    pub kind: u32,
    pub flags: u32,
    pub file: i64,
    pub offset: u32,
    /// Of what's mapped.
    pub size: u32,
    pub from: *mut c_void,
    pub chunk: *mut Chunk,
}

/// `struct spa_chunk`: the part of it that's the picture.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Chunk {
    pub offset: u32,
    pub size: u32,
    pub row: i32,
    pub flags: i32,
}

/// `struct spa_meta_header`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Header {
    pub flags: u32,
    pub offset: u32,
    pub at: i64,
    pub decoded_after: i64,
    pub number: u64,
}

/// `struct spa_meta_region`: the part that's to be shown.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}
