//! With a PipeWire of its own, and a stream of the test's that stands in for a desktop.
#![allow(clippy::unwrap_used)]

use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use super::library::functions;
use super::*;
use crate::{Picture, Sharing};

functions! {
    /// What only a desktop does.
    Giving {
        pw_stream_get_node_id(Object) -> u32;
        pw_stream_trigger_process(Object) -> c_int;
    }
}

/// Lets itself be told when to give a picture, and has its own memory made for it.
const GIVES: u32 = 1 << 3 | 1 << 2;
const OUTPUT: u32 = 1;
const ANY: u32 = u32::MAX;
const WAIT: Duration = Duration::from_secs(5);

struct Daemon {
    process: Child,
    folder: PathBuf,
}

impl Daemon {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!(
            "voicaw-pipewire-{:?}-{}",
            thread::current().id(),
            std::process::id()
        ));
        std::fs::create_dir_all(&folder).unwrap();
        let process = Command::new("pipewire")
            .arg("-c")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/src/pipewire/test.conf"))
            .env("XDG_RUNTIME_DIR", &folder)
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Self { process, folder }
    }

    fn socket(&self) -> OwnedFd {
        let end = Instant::now() + WAIT;
        loop {
            match UnixStream::connect(self.folder.join("pipewire-0")) {
                Ok(it) => return it.into(),
                Err(error) if error.kind() == ErrorKind::NotFound && Instant::now() < end => {}
                Err(error) if Instant::now() > end => panic!("{error}"),
                Err(_) => {}
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// What a desktop's session manager does.
    fn link(&self) {
        let folder = self.folder.clone();
        thread::spawn(move || {
            let end = Instant::now() + WAIT;
            while Instant::now() < end {
                let linked = Command::new("pw-link")
                    .args(["desktop:capture_1", "voicaw-screen:input_1"])
                    .env("XDG_RUNTIME_DIR", &folder)
                    .stderr(Stdio::null())
                    .status();
                if linked.unwrap().success() {
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A picture to give.
#[derive(Clone, Copy)]
struct Given {
    colour: [u8; 4],
    part: Region,
    /// Only the pointer has moved: there's nothing in it.
    is_empty: bool,
    is_broken: bool,
}

const EVERYWHERE: Region = Region { x: 0, y: 0, width: 0, height: 0 };

impl Given {
    fn of(colour: [u8; 4]) -> Self {
        Self { colour, part: EVERYWHERE, is_empty: false, is_broken: false }
    }
}

struct Desktop {
    library: &'static Library,
    giving: Giving,
    thread: Object,
    context: Object,
    core: Object,
    told: *mut Told,
    hook: *mut Hook,
}

struct Told {
    library: &'static Library,
    stream: Object,
    size: (u32, u32),
    next: Given,
    /// So many asked for by those who watch.
    most: Option<Value>,
}

/// Longer than they need to be.
fn row((width, _): (u32, u32)) -> usize {
    width as usize * PIXEL + 64
}

fn offers(size: (u32, u32), colours: u32) -> Described {
    let none = Value::Fraction(0, 1);
    let (one, most) = (Value::Fraction(1, 1), Value::Fraction(144, 1));
    Described::new(
        said::FORMAT,
        said::EACH_FORMAT,
        &[
            (said::MEDIA, Allowed::Only(Value::Id(said::VIDEO))),
            (said::SORT, Allowed::Only(Value::Id(said::RAW))),
            (said::COLOURS, Allowed::Only(Value::Id(colours))),
            (said::SIZE, Allowed::Only(Value::Size(size.0, size.1))),
            (said::PER_SECOND, Allowed::Only(none)),
            (said::MOST_PER_SECOND, Allowed::Between(most, [one, most])),
        ],
    )
}

unsafe extern "C" fn agreed(data: Object, which: u32, pod: library::Pod) {
    if which != said::THE_FORMAT || pod.is_null() {
        return;
    }
    // SAFETY: as in the parent.
    let (it, about) = unsafe { (&mut *data.cast::<Told>(), pod::read(pod)) };
    let most = about.iter().find(|(its, _)| *its == said::MOST_PER_SECOND);
    it.most = most.map(|(_, value)| *value);
    let bytes = row(it.size) * it.size.1 as usize;
    let number = |it: usize| Allowed::Only(Value::Int(it as i32));
    let meta = |kind, size| {
        let about =
            [(said::META_KIND, Allowed::Only(Value::Id(kind))), (said::META_SIZE, number(size))];
        Described::new(said::META, said::THE_META, &about)
    };
    let all = [
        Described::new(
            said::BUFFERS,
            said::THE_BUFFERS,
            // How many, of one part, of so many bytes with rows of so many, in a file.
            &[
                (1, Allowed::Between(Value::Int(4), [Value::Int(2), Value::Int(8)])),
                (2, number(1)),
                (3, number(bytes)),
                (4, number(row(it.size))),
                (6, Allowed::Bits(1 << 2)),
            ],
        ),
        meta(said::HEADER, size_of::<Header>()),
        meta(said::CROP, size_of::<Region>()),
    ];
    let mut pods = all.each_ref().map(Described::as_pod);
    // SAFETY: as in the parent.
    unsafe { (it.library.pw_stream_update_params)(it.stream, pods.as_mut_ptr(), 3) };
}

unsafe extern "C" fn give(data: Object) {
    // SAFETY: as in the parent; what's written is what was asked for in `agreed`.
    unsafe {
        let it = &mut *data.cast::<Told>();
        let buffer = (it.library.pw_stream_dequeue_buffer)(it.stream);
        if buffer.is_null() {
            return;
        }
        let contents = &*(*buffer).buffer;
        let Given { colour, part, is_empty, is_broken } = it.next;
        for at in 0..contents.metas as usize {
            let meta = &*contents.meta.add(at);
            match meta.kind {
                said::HEADER => {
                    let flags = if is_broken { said::HEADER_BROKEN } else { 0 };
                    let header = Header { flags, offset: 0, at: 0, decoded_after: 0, number: 0 };
                    meta.data.cast_mut().cast::<Header>().write(header);
                }
                said::CROP => meta.data.cast_mut().cast::<Region>().write(part),
                _ => {}
            }
        }
        let data = &*contents.data;
        let (row, height) = (row(it.size), it.size.1 as usize);
        let pixels = std::slice::from_raw_parts_mut(data.from.cast::<u8>(), row * height);
        // Outside of the part, and after each row, it's white.
        pixels.fill(255);
        let whole = Region { x: 0, y: 0, width: it.size.0, height: it.size.1 };
        let its = if part.width > 0 { part } else { whole };
        for y in 0..its.height as usize {
            let from = (its.y as usize + y) * row + its.x as usize * PIXEL;
            let line = &mut pixels[from..][..its.width as usize * PIXEL];
            line.as_chunks_mut().0.fill(colour);
        }
        let size = if is_empty { 0 } else { (row * height) as u32 };
        data.chunk.write(Chunk { offset: 0, size, row: row as i32, flags: 0 });
        (it.library.pw_stream_queue_buffer)(it.stream, buffer);
    }
}

static GIVEN: Events = Events { param_changed: Some(agreed), process: Some(give), ..Events::NONE };

impl Desktop {
    fn new(daemon: &Daemon, size: (u32, u32), colours: u32) -> Self {
        let library = library().unwrap();
        let giving = Giving::load().unwrap();
        // SAFETY: as in the parent.
        unsafe {
            let thread = (library.pw_thread_loop_new)(c"desktop".as_ptr(), null());
            let own = (library.pw_thread_loop_get_loop)(thread);
            let context = (library.pw_context_new)(own, null_mut(), 0);
            let socket = daemon.socket().into_raw_fd();
            let core = (library.pw_context_connect_fd)(context, socket, null_mut(), 0);
            let about = (library.pw_properties_new)(
                c"media.class".as_ptr(),
                c"Video/Source".as_ptr(),
                c"node.name".as_ptr(),
                c"desktop".as_ptr(),
                null::<c_void>(),
            );
            let stream = (library.pw_stream_new)(core, c"desktop".as_ptr(), about);
            let next = Given::of([0; 4]);
            let told = Told { library, stream, size, next, most: None };
            let (told, hook) = (Box::into_raw(Box::new(told)), Box::into_raw(Box::new(Hook::NEW)));
            (library.pw_stream_add_listener)(stream, hook, &raw const GIVEN, told.cast());
            let format = offers(size, colours);
            let mut formats = [format.as_pod()];
            let went =
                (library.pw_stream_connect)(stream, OUTPUT, ANY, GIVES, formats.as_mut_ptr(), 1);
            assert!(went >= 0 && (library.pw_thread_loop_start)(thread) >= 0);
            Self { library, giving, thread, context, core, told, hook }
        }
    }

    fn with<T>(&self, act: impl FnOnce(&mut Told) -> T) -> T {
        // SAFETY: nobody else looks without the lock.
        unsafe {
            (self.library.pw_thread_loop_lock)(self.thread);
            let done = act(&mut *self.told);
            (self.library.pw_thread_loop_unlock)(self.thread);
            done
        }
    }

    fn node(&self) -> u32 {
        let end = Instant::now() + WAIT;
        loop {
            // SAFETY: it's there, and the lock is held.
            let node = self.with(|it| unsafe { (self.giving.pw_stream_get_node_id)(it.stream) });
            if node != ANY {
                return node;
            }
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn gives(&self, next: Given) {
        self.with(|it| {
            it.next = next;
            // SAFETY: as above.
            unsafe { (self.giving.pw_stream_trigger_process)(it.stream) };
        });
    }

    fn resizes(&self, size: (u32, u32), colours: u32) {
        self.with(|it| {
            it.size = size;
            let format = offers(size, colours);
            let mut formats = [format.as_pod()];
            // SAFETY: as above.
            unsafe { (it.library.pw_stream_update_params)(it.stream, formats.as_mut_ptr(), 1) };
        });
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // SAFETY: as in the parent.
        unsafe {
            (self.library.pw_thread_loop_stop)(self.thread);
            (self.library.pw_stream_destroy)((*self.told).stream);
            drop(Box::from_raw(self.told));
            drop(Box::from_raw(self.hook));
            (self.library.pw_core_disconnect)(self.core);
            (self.library.pw_context_destroy)(self.context);
            (self.library.pw_thread_loop_destroy)(self.thread);
        }
    }
}

/// Its size, and its colour if it's all the same.
type Seen = ((u32, u32), Option<[u8; 3]>);

fn share(daemon: &Daemon, desktop: &Desktop, quality: Quality) -> (Sharing, Receiver<Seen>) {
    let (see, seen) = channel();
    daemon.link();
    let on_picture = move |it: Picture<'_>| {
        let colour = [it.brightness[0], it.colour[0], it.colour[1]];
        let is_same = it.brightness.iter().all(|one| *one == colour[0]);
        let _ = see.send(((it.width, it.height), is_same.then_some(colour)));
    };
    let chosen = (daemon.socket(), desktop.node());
    (Sharing::start_chosen(chosen, quality, on_picture).unwrap(), seen)
}

const RED: [u8; 4] = [0, 0, 255, 0];
const BLUE: [u8; 4] = [255, 0, 0, 0];
const SEEN_RED: Option<[u8; 3]> = Some([81, 90, 240]);
const SEEN_BLUE: Option<[u8; 3]> = Some([41, 240, 110]);

/// Given until it's seen: the first ones may come before all's agreed on.
fn until(desktop: &Desktop, given: Given, seen: &Receiver<Seen>, right: Seen) {
    let (end, mut last) = (Instant::now() + WAIT, None);
    while Instant::now() < end {
        desktop.gives(given);
        while let Ok(it) = seen.recv_timeout(Duration::from_millis(50)) {
            if it == right {
                return;
            }
            last = Some(it);
        }
    }
    panic!("not {right:?}, but {last:?}");
}

#[test]
fn it_shows_what_a_desktop_gives() {
    let daemon = Daemon::new();
    let desktop = Desktop::new(&daemon, (640, 400), said::BGRX);
    let (sharing, seen) = share(&daemon, &desktop, Quality { height: None, per_second: 30 });
    until(&desktop, Given::of(RED), &seen, ((640, 400), SEEN_RED));
    assert_eq!(desktop.with(|it| it.most), Some(Value::Fraction(30, 1)));

    // Neither one with nothing in it nor a broken one is seen.
    desktop.gives(Given { is_empty: true, ..Given::of(BLUE) });
    desktop.gives(Given { is_broken: true, ..Given::of(BLUE) });
    let from = Instant::now();
    let mut count = 0;
    while from.elapsed() < Duration::from_millis(2300) {
        if let Ok(it) = seen.recv_timeout(Duration::from_millis(50)) {
            assert_eq!(it, ((640, 400), SEEN_RED));
            count += 1;
        }
    }
    assert!((1..=3).contains(&count), "{count} without a change");

    // A window that's smaller than what it's in.
    let part = Region { x: 100, y: 30, width: 320, height: 200 };
    until(&desktop, Given { part, ..Given::of(BLUE) }, &seen, ((320, 200), SEEN_BLUE));

    // No more often than asked, and the last one isn't left out.
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(1) {
        desktop.gives(Given::of(BLUE));
        thread::sleep(Duration::from_millis(5));
    }
    desktop.gives(Given::of(RED));
    thread::sleep(Duration::from_millis(200));
    let all: Vec<_> = seen.try_iter().collect();
    assert!((20..=36).contains(&all.len()), "{} in a second", all.len());
    assert_eq!(all.last(), Some(&((640, 400), SEEN_RED)));

    // Another size, and the colours the other way round.
    desktop.resizes((800, 300), said::RGBA);
    until(&desktop, Given::of(RED), &seen, ((800, 300), SEEN_BLUE));
    drop(sharing);
    assert!(seen.try_iter().count() < 9 && seen.recv().is_err());

    // Again, made smaller, until PipeWire's gone.
    let (sharing, seen) = share(&daemon, &desktop, Quality { height: Some(150), per_second: 15 });
    until(&desktop, Given::of(BLUE), &seen, ((266, 100), SEEN_RED));
    drop(daemon);
    ends(&seen);
    drop(sharing);
}

#[test]
fn it_ends_with_what_is_shared() {
    let daemon = Daemon::new();
    let desktop = Desktop::new(&daemon, (64, 40), said::BGRX);
    let (_sharing, seen) = share(&daemon, &desktop, Quality { height: None, per_second: 30 });
    until(&desktop, Given::of(RED), &seen, ((64, 40), SEEN_RED));
    drop(desktop);
    ends(&seen);
}

fn ends(seen: &Receiver<Seen>) {
    let end = Instant::now() + WAIT;
    while seen.recv_timeout(WAIT).is_ok() {
        assert!(Instant::now() < end, "it goes on without it");
    }
}

#[test]
fn it_says_so_without_pipewire() {
    let (ours, theirs) = UnixStream::pair().unwrap();
    drop(theirs);
    let quality = Quality { height: None, per_second: 30 };
    let from = Instant::now();
    assert!(Sharing::start_chosen((ours.into(), 1), quality, |_| {}).is_err());
    assert!(from.elapsed() < SOON);
}
