//! The microphone, through the chain, a frame at a time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle, Thread};
use std::time::{Duration, Instant};

use rtrb::{Consumer, RingBuffer};

use crate::{Chain, Error, FRAME, Frame, Level, Playing, RATE, Settings, Sound, locked};

/// What the microphone has to say.
pub enum Heard<'a> {
    /// The next 10 ms to send.
    Frame(&'a Frame, Level),
    /// It went away (the last thing it says): open it again, on another device if there is one.
    Lost,
}

/// The microphone, on until this is dropped (which waits for the frame it's on, so nothing's heard after).
pub struct Microphone {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// Stopped first.
    stream: Option<crate::devices::Stream>,
}

#[derive(Default)]
struct Shared {
    /// Changed settings, until the thread takes them.
    settings: Mutex<Option<Settings>>,
    off: AtomicBool,
    /// The stream ended.
    over: AtomicBool,
}

/// Devices never go quiet, they send silence. This long without a word and it's gone. (Bluetooth can take
/// a few seconds to change over.)
const GONE: Duration = Duration::from_secs(5);

/// Tells the thread when the stream's end of the ring goes.
struct Ending {
    shared: Arc<Shared>,
    thread: Thread,
}

impl Drop for Ending {
    fn drop(&mut self) {
        self.shared.over.store(true, Ordering::Release);
        self.thread.unpark();
    }
}

impl Microphone {
    pub fn open(
        sound: &Sound,
        device: Option<&str>,
        settings: Settings,
        playing: &Playing,
        on_heard: impl FnMut(Heard) + Send + 'static,
    ) -> Result<Self, Error> {
        let (mut samples, ring) = RingBuffer::new(RATE as usize / 2);
        let shared = Arc::new(Shared::default());
        let thread = thread::Builder::new()
            .name("microphone".into())
            .spawn({
                let (shared, playing) = (shared.clone(), playing.clone());
                move || run(&shared, ring, &playing, settings, on_heard)
            })
            .map_err(|error| Error::Other(error.into()))?;
        let ending = Ending { shared: shared.clone(), thread: thread.thread().clone() };
        // Made first, so that the thread is stopped if the device can't be opened.
        let mut microphone = Self { shared, thread: Some(thread), stream: None };
        let hear = move |heard: &[f32]| {
            // Full only if the thread's been held up for half a second: the rest is lost.
            let room = samples.slots().min(heard.len());
            if let Ok(chunk) = samples.write_chunk_uninit(room) {
                chunk.fill_from_iter(heard.iter().copied());
            }
            ending.thread.unpark();
        };
        microphone.stream = Some(sound.host()?.hear(device, Box::new(hear))?);
        Ok(microphone)
    }

    /// Other settings, from the next frame, without a gap.
    pub fn set(&self, settings: Settings) {
        *locked(&self.shared.settings) = Some(settings);
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.shared.off.store(true, Ordering::Release);
        self.stream = None;
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            // Dropped by `on_heard` itself, it can't wait for itself.
            if thread.thread().id() != thread::current().id() {
                let _ = thread.join();
            }
        }
    }
}

fn run(
    shared: &Shared,
    mut ring: Consumer<f32>,
    playing: &Playing,
    settings: Settings,
    mut on_heard: impl FnMut(Heard),
) {
    let mut chain = Chain::new(settings);
    playing.forget();
    let mut last = Instant::now();
    while !shared.off.load(Ordering::Acquire) {
        // Before looking at the ring: what came before the end is still heard.
        let over = shared.over.load(Ordering::Acquire);
        let Ok(chunk) = ring.read_chunk(FRAME) else {
            if over || last.elapsed() > GONE {
                return on_heard(Heard::Lost);
            }
            thread::park_timeout(GONE);
            continue;
        };
        let mut frame = [0.; FRAME];
        frame.iter_mut().zip(chunk).for_each(|(sample, heard)| *sample = heard);
        last = Instant::now();
        if let Some(settings) = locked(&shared.settings).take() {
            chain.set(settings);
        }
        while let Some(playing) = playing.next() {
            chain.playing(&playing);
        }
        let level = chain.process(&mut frame);
        on_heard(Heard::Frame(&frame, level));
    }
}
