//! What a desktop gives the pictures of once the person has said yes, through PipeWire. Only through memory: a desktop has them on its
//! graphics card, and fetches them from there when that's all that's asked for.

// PipeWire's own interface, which is C's.
#![allow(unsafe_code)]

mod library;
mod pod;
#[cfg(test)]
mod tests;

use std::ffi::{CStr, c_int, c_void};
use std::os::fd::{IntoRawFd, OwnedFd};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use library::{Buffer, Chunk, Events, Header, Hook, Library, Object, Region, Text, library};
use pod::{Allowed, Object as Described, Value};

use crate::nv12::{Drawing, Order, PIXEL};
use crate::watching::Watched;
use crate::{Error, Quality};

type Result<T, E = Error> = std::result::Result<T, E>;

/// What it's called among all that's in PipeWire.
const NAME: &CStr = c"voicaw-screen";
/// Until the desktop says what the pictures will be like.
const SOON: Duration = Duration::from_secs(10);

/// Without a format for as long, there's nothing at the other end any more, which nobody says: for another size, the next one
/// follows at once.
const ALONE: Duration = Duration::from_secs(2);

/// The numbers of what's told, as PipeWire's headers have them.
mod said {
    pub const FORMAT: u32 = 0x4_0003;
    pub const BUFFERS: u32 = 0x4_0004;
    pub const META: u32 = 0x4_0005;

    /// Parameters of a stream.
    pub const EACH_FORMAT: u32 = 3;
    pub const THE_FORMAT: u32 = 4;
    pub const THE_BUFFERS: u32 = 5;
    pub const THE_META: u32 = 6;

    pub const MEDIA: u32 = 1;
    pub const SORT: u32 = 2;
    pub const COLOURS: u32 = 0x2_0001;
    pub const SIZE: u32 = 0x2_0003;
    pub const PER_SECOND: u32 = 0x2_0004;
    /// For something that only has pictures when it changes.
    pub const MOST_PER_SECOND: u32 = 0x2_0005;

    pub const VIDEO: u32 = 2;
    pub const RAW: u32 = 1;
    /// Blue, green, red and nothing. (RGBx and the like.)
    pub const BGRX: u32 = 8;
    pub const RGBX: u32 = 7;
    pub const BGRA: u32 = 12;
    pub const RGBA: u32 = 11;

    pub const HOW_MANY: u32 = 1;
    pub const KINDS: u32 = 6;
    /// Memory, and memory that's a file.
    pub const MEMORY: i32 = 1 << 1 | 1 << 2;

    pub const META_KIND: u32 = 1;
    pub const META_SIZE: u32 = 2;
    pub const HEADER: u32 = 1;
    pub const CROP: u32 = 2;
    /// In a header, or in a chunk.
    pub const HEADER_BROKEN: u32 = 1 << 1;
    pub const CHUNK_BROKEN: i32 = 1 << 0;

    pub const INPUT: u32 = 0;
    /// Connected by whoever connects them there, not to another when it's gone, and with its memory where it can be read.
    pub const HOW: u32 = 1 << 0 | 1 << 7 | 1 << 2;

    pub const FAILED: i32 = -1;
    pub const UNCONNECTED: i32 = 0;
}

/// What PipeWire's thread and ours both look at, with the loop's lock.
struct Stream {
    library: &'static Library,
    thread: Object,
    stream: Object,
    format: Option<(u32, u32, Order)>,
    /// Since when it has had none, after it had one.
    alone: Option<Instant>,
    /// The last picture, which is ours until it's given back.
    held: *mut Buffer,
    /// It hasn't been drawn.
    is_new: bool,
    over: Option<Error>,
}

impl Stream {
    fn give_back(&mut self) {
        let held = std::mem::replace(&mut self.held, null_mut());
        if !held.is_null() {
            // SAFETY: it was taken from there, and not given back.
            unsafe { (self.library.pw_stream_queue_buffer)(self.stream, held) };
        }
        self.is_new = false;
    }

    /// The pixels and their row, and where the picture is in them. None if there aren't any in it: some only say that the
    /// pointer has moved.
    ///
    /// # Safety
    ///
    /// `buffer` is one of the stream's, and hasn't been given back for as long as this is used.
    unsafe fn contents<'a>(buffer: *mut Buffer) -> Option<(&'a [u8], usize, Option<Region>)> {
        // SAFETY: as PipeWire's headers have it: so many of each, and each meta as long as it says.
        unsafe {
            let it = &*(*buffer).buffer;
            let mut part = None;
            for at in 0..it.metas as usize {
                let meta = &*it.meta.add(at);
                let fits = |size: usize| !meta.data.is_null() && meta.size as usize >= size;
                match meta.kind {
                    said::HEADER if fits(size_of::<Header>()) => {
                        let header = meta.data.cast::<Header>().read();
                        if header.flags & said::HEADER_BROKEN != 0 {
                            return None;
                        }
                    }
                    said::CROP if fits(size_of::<Region>()) => {
                        let region = meta.data.cast::<Region>().read();
                        part = (region.width > 0 && region.height > 0).then_some(region);
                    }
                    _ => {}
                }
            }
            if it.datas == 0 {
                return None;
            }
            let data = &*it.data;
            if data.from.is_null() || data.chunk.is_null() {
                return None;
            }
            let Chunk { offset, size, row, flags } = data.chunk.read();
            if size == 0 || row <= 0 || flags & said::CHUNK_BROKEN != 0 {
                return None;
            }
            let all = std::slice::from_raw_parts(data.from.cast::<u8>(), data.size as usize);
            let end = (offset as usize).saturating_add(size as usize).min(all.len());
            Some((all.get(offset as usize..end)?, row as usize, part))
        }
    }

    /// Draws the last one, unless there's nothing in it that can be.
    fn draw(&mut self, drawing: &mut Drawing, limit: Option<u32>) -> Result<bool> {
        self.is_new = false;
        let Some((width, height, order)) = self.format else { return Ok(false) };
        // SAFETY: it's held, and the lock is.
        let Some((pixels, row, part)) = (unsafe { Self::contents(self.held) }) else {
            return Ok(false);
        };
        let whole = Region { x: 0, y: 0, width, height };
        let (from, size) = inside(part.unwrap_or(whole), (width, height), row);
        let needed = (size.1 as usize - 1) * row + size.0 as usize * PIXEL;
        let pixels = pixels.get(from..).filter(|it| it.len() >= needed);
        // Too little for so large a picture.
        let Some(pixels) = pixels else { return Ok(false) };
        drawing.draw(size, (pixels, row, order), limit)?;
        Ok(true)
    }
}

/// Where a part begins, and its size, no larger than there's picture.
fn inside(part: Region, (width, height): (u32, u32), row: usize) -> (usize, (u32, u32)) {
    let edge = |from: i32, all: u32| u32::try_from(from).unwrap_or(0).min(all - 1);
    let (x, y) = (edge(part.x, width), edge(part.y, height));
    let size = (part.width.min(width - x), part.height.min(height - y));
    (y as usize * row + x as usize * PIXEL, size)
}

/// # Safety
///
/// `data` is what the listener was added with. PipeWire calls these with its loop's lock.
unsafe fn ours<'a>(data: Object) -> &'a mut Stream {
    // SAFETY: a `Stream` that's there for longer than the listener.
    unsafe { &mut *data.cast::<Stream>() }
}

unsafe extern "C" fn state_changed(data: Object, _: c_int, state: c_int, error: Text) {
    // SAFETY: as above, and the error is a text or null.
    let (it, error) = unsafe {
        let why = || CStr::from_ptr(error).to_string_lossy().into_owned();
        (ours(data), (!error.is_null()).then(why))
    };
    match state {
        // The node's gone, or something else is wrong: before there were pictures, someone wants to know what.
        said::FAILED if it.format.is_none() && it.alone.is_none() => {
            it.over = Some(Error::Other(error.unwrap_or_default()));
        }
        said::FAILED | said::UNCONNECTED => it.over = Some(Error::Gone),
        _ => return,
    }
    // SAFETY: the loop is there, and it's locked.
    unsafe { (it.library.pw_thread_loop_signal)(it.thread, false) };
}

unsafe extern "C" fn param_changed(data: Object, which: u32, pod: library::Pod) {
    if which != said::THE_FORMAT {
        return;
    }
    // SAFETY: as above.
    let (it, about) = unsafe { (ours(data), pod::read(pod)) };
    it.give_back();
    if it.format.take().is_some() {
        it.alone = Some(Instant::now());
    }
    let find = |key| about.iter().find(|(its, _)| *its == key).map(|(_, value)| *value);
    let order = match find(said::COLOURS) {
        Some(Value::Id(said::BGRX | said::BGRA)) => Order::BlueFirst,
        Some(Value::Id(said::RGBX | said::RGBA)) => Order::RedFirst,
        // It has none for now.
        _ => return,
    };
    let Some(Value::Size(width @ 1.., height @ 1..)) = find(said::SIZE) else { return };
    it.format = Some((width, height, order));
    it.alone = None;
    let number = |it: usize| Allowed::Only(Value::Int(it as i32));
    let some = Allowed::Between(Value::Int(4), [Value::Int(2), Value::Int(16)]);
    let buffers = [(said::HOW_MANY, some), (said::KINDS, Allowed::Bits(said::MEMORY))];
    let meta = |kind, size| {
        let about =
            [(said::META_KIND, Allowed::Only(Value::Id(kind))), (said::META_SIZE, number(size))];
        Described::new(said::META, said::THE_META, &about)
    };
    let all = [
        Described::new(said::BUFFERS, said::THE_BUFFERS, &buffers),
        meta(said::HEADER, size_of::<Header>()),
        meta(said::CROP, size_of::<Region>()),
    ];
    let mut pods = all.each_ref().map(Described::as_pod);
    // SAFETY: they're there until it returns, by when they've been copied.
    unsafe {
        (it.library.pw_stream_update_params)(it.stream, pods.as_mut_ptr(), pods.len() as u32);
        (it.library.pw_thread_loop_signal)(it.thread, false);
    }
}

unsafe extern "C" fn remove_buffer(data: Object, buffer: *mut Buffer) {
    // SAFETY: as above.
    let it = unsafe { ours(data) };
    if it.held == buffer {
        it.held = null_mut();
        it.is_new = false;
    }
}

unsafe extern "C" fn process(data: Object) {
    // SAFETY: as above, and a buffer is ours from when it's taken until it's given back.
    unsafe {
        let it = ours(data);
        loop {
            let next = (it.library.pw_stream_dequeue_buffer)(it.stream);
            if next.is_null() {
                return;
            }
            if Stream::contents(next).is_none() {
                (it.library.pw_stream_queue_buffer)(it.stream, next);
                continue;
            }
            it.give_back();
            it.held = next;
            it.is_new = true;
        }
    }
}

static EVENTS: Events = Events {
    state_changed: Some(state_changed),
    param_changed: Some(param_changed),
    remove_buffer: Some(remove_buffer),
    process: Some(process),
    ..Events::NONE
};

/// Whatever there is of it so far is taken down again when it's dropped.
pub struct Watch {
    library: &'static Library,
    thread: Object,
    context: Object,
    core: Object,
    /// Also PipeWire's, until the stream's destroyed.
    stream: *mut Stream,
    hook: *mut Hook,
    limit: Option<u32>,
    drawing: Drawing,
}

impl Watch {
    pub fn start((socket, node): (OwnedFd, u32), quality: Quality) -> Result<Self> {
        let library = library()?;
        // SAFETY: the loop isn't started, so nothing else is looking.
        let thread =
            made("a loop", unsafe { (library.pw_thread_loop_new)(c"screen".as_ptr(), null()) })?;
        let mut it = Self {
            library,
            thread,
            context: null_mut(),
            core: null_mut(),
            stream: null_mut(),
            hook: Box::into_raw(Box::new(Hook::NEW)),
            limit: quality.height,
            drawing: Drawing::default(),
        };
        // SAFETY: each is made with the one before, and the socket is PipeWire's from here. What's listened with is there until
        // the stream is destroyed (`Drop`).
        unsafe {
            let own = (library.pw_thread_loop_get_loop)(thread);
            it.context = made("a context", (library.pw_context_new)(own, null_mut(), 0))?;
            let socket = socket.into_raw_fd();
            let core = (library.pw_context_connect_fd)(it.context, socket, null_mut(), 0);
            it.core = made("a connection", core)?;
            let about = (library.pw_properties_new)(
                c"media.type".as_ptr(),
                c"Video".as_ptr(),
                c"media.category".as_ptr(),
                c"Capture".as_ptr(),
                c"media.role".as_ptr(),
                c"Screen".as_ptr(),
                c"node.name".as_ptr(),
                NAME.as_ptr(),
                null::<c_void>(),
            );
            let stream = (library.pw_stream_new)(it.core, NAME.as_ptr(), about);
            it.stream = Box::into_raw(Box::new(Stream {
                library,
                thread,
                stream: made("a stream", stream)?,
                format: None,
                alone: None,
                held: null_mut(),
                is_new: false,
                over: None,
            }));
            (library.pw_stream_add_listener)(stream, it.hook, &raw const EVENTS, it.stream.cast());
            let format = wanted(quality.per_second);
            let mut formats = [format.as_pod()];
            let how = said::HOW;
            let all = formats.as_mut_ptr();
            let went = (library.pw_stream_connect)(stream, said::INPUT, node, how, all, 1);
            if went < 0 || (library.pw_thread_loop_start)(thread) < 0 {
                return Err(Error::Other("PipeWire doesn't start".into()));
            }
        }
        it.with(|it, stream| {
            let end = Instant::now() + SOON;
            while stream().format.is_none() {
                if let Some(error) = stream().over.take() {
                    return Err(error);
                }
                if Instant::now() > end {
                    return Err(Error::Other("no pictures come".into()));
                }
                // SAFETY: the lock is held, which it gives up meanwhile.
                unsafe { (it.library.pw_thread_loop_timed_wait)(it.thread, 1) };
            }
            Ok(())
        })?;
        Ok(it)
    }

    /// With the loop's lock. The stream is looked at anew each time, as others may while it's waited for them.
    fn with<T>(&mut self, act: impl FnOnce(&mut Self, &dyn Fn() -> &'static mut Stream) -> T) -> T {
        let (library, thread, stream) = (self.library, self.thread, self.stream);
        // SAFETY: the loop is running, and it isn't this thread's.
        unsafe { (library.pw_thread_loop_lock)(thread) };
        // SAFETY: nobody else looks at it without the lock.
        let done = act(self, &|| unsafe { &mut *stream });
        // SAFETY: as above.
        unsafe { (library.pw_thread_loop_unlock)(thread) };
        done
    }
}

impl Watched for Watch {
    fn look(&mut self) -> Result<bool> {
        self.with(|it, stream| {
            let stream = stream();
            if let Some(over) = stream.over.take() {
                return Err(over);
            }
            if stream.alone.is_some_and(|since| since.elapsed() > ALONE) {
                return Err(Error::Gone);
            }
            if !stream.is_new { Ok(false) } else { stream.draw(&mut it.drawing, it.limit) }
        })
    }

    fn drawing(&self) -> &Drawing {
        &self.drawing
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the other way round from how they were made, those that were. After the loop has stopped nothing else is
        // looking at any of it.
        unsafe {
            (self.library.pw_thread_loop_stop)(self.thread);
            if !self.stream.is_null() {
                (self.library.pw_stream_destroy)((*self.stream).stream);
                drop(Box::from_raw(self.stream));
            }
            drop(Box::from_raw(self.hook));
            if !self.core.is_null() {
                (self.library.pw_core_disconnect)(self.core);
            }
            if !self.context.is_null() {
                (self.library.pw_context_destroy)(self.context);
            }
            (self.library.pw_thread_loop_destroy)(self.thread);
        }
    }
}

fn made(what: &str, it: Object) -> Result<Object> {
    let why =
        || Error::Other(format!("PipeWire has no {what}: {}", std::io::Error::last_os_error()));
    if it.is_null() { Err(why()) } else { Ok(it) }
}

/// Any size, in colours that can be drawn from.
fn wanted(per_second: u32) -> Described {
    let colours = [said::BGRX, said::BGRA, said::RGBX, said::RGBA].map(Value::Id);
    let sizes = [Value::Size(1, 1), Value::Size(16384, 16384)];
    let most = Value::Fraction(per_second.max(1), 1);
    // Whoever always has as many may have more, and those are left out here.
    let any = [Value::Fraction(0, 1), Value::Fraction(1000, 1)];
    Described::new(
        said::FORMAT,
        said::EACH_FORMAT,
        &[
            (said::MEDIA, Allowed::Only(Value::Id(said::VIDEO))),
            (said::SORT, Allowed::Only(Value::Id(said::RAW))),
            (said::COLOURS, Allowed::One(&colours)),
            (said::SIZE, Allowed::Between(Value::Size(1920, 1080), sizes)),
            (said::PER_SECOND, Allowed::Between(most, any)),
            (said::MOST_PER_SECOND, Allowed::Between(most, [Value::Fraction(1, 1), most])),
        ],
    )
}
