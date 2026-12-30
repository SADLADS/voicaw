//! Cameras on Linux: V4L2, as today's app has them.

use std::io;
use std::time::{Duration, Instant};

use linuxvideo::format::{FrameIntervals, FrameSizes, PixFormat, PixelFormat};
use linuxvideo::stream::ReadStream;
use linuxvideo::{CapabilityFlags, Device, Fract};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;

use crate::choose::{Mode, best};
use crate::colours::{Coming, Kind, Room};
use crate::{Camera, Error, Picture, Source};

/// The easiest first.
const KINDS: [(PixelFormat, Kind); 6] = [
    (PixelFormat::from_fourcc(*b"NV12"), Kind::Nv12),
    (PixelFormat::from_fourcc(*b"YU12"), Kind::I420),
    (PixelFormat::from_fourcc(*b"YUYV"), Kind::Yuyv),
    (PixelFormat::from_fourcc(*b"UYVY"), Kind::Uyvy),
    (PixelFormat::from_fourcc(*b"MJPG"), Kind::Jpeg),
    (PixelFormat::from_fourcc(*b"JPEG"), Kind::Jpeg),
];
/// Until it's asked again whether we want any more.
const WAIT: Timespec = Timespec { tv_sec: 0, tv_nsec: 100_000_000 };
/// One that gave pictures and gives none for so long is lost.
const SILENT: Duration = Duration::from_secs(5);

fn why(error: &io::Error) -> Error {
    match Errno::from_io_error(error) {
        Some(Errno::ACCESS | Errno::PERM) => Error::NotAllowed,
        Some(Errno::BUSY) => Error::Busy,
        Some(Errno::NODEV | Errno::NOENT | Errno::NXIO) => Error::NoCamera,
        _ => Error::Other(error.to_string()),
    }
}

/// One that films, and what it's called. One camera may have several devices, of which only one does.
fn camera(device: &Device) -> io::Result<Option<Camera>> {
    let about = device.capabilities()?;
    if !about.device_capabilities().contains(CapabilityFlags::VIDEO_CAPTURE) {
        return Ok(None);
    }
    let name = about.card().to_owned();
    let id = format!("{name} ({})", about.bus_info());
    Ok(mode(device).map(|_| Camera { id, name }))
}

/// In the order they came in. And why others couldn't be asked.
fn all() -> (Vec<(Camera, Device)>, Option<Error>) {
    let mut paths: Vec<_> = std::fs::read_dir("/dev")
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let path = file.ok()?.path();
            let number = path.file_name()?.to_str()?.strip_prefix("video")?.parse::<u32>().ok()?;
            Some((number, path))
        })
        .collect();
    paths.sort();
    let (mut found, mut trouble) = (Vec::new(), None);
    for (_, path) in paths {
        let asked = Device::open(path).and_then(|device| Ok((camera(&device)?, device)));
        match asked {
            Ok((camera, device)) => found.extend(camera.map(|it| (it, device))),
            Err(error) => trouble = Some(why(&error)),
        }
    }
    (found, trouble)
}

pub(crate) fn cameras() -> Vec<Camera> {
    all().0.into_iter().map(|(camera, _)| camera).collect()
}

/// The best it can do.
fn mode(device: &Device) -> Option<Mode<PixelFormat>> {
    let mut modes = Vec::new();
    for (what, _) in KINDS {
        // Those it can't do fail here.
        let sizes = match device.frame_sizes(what) {
            Ok(FrameSizes::Discrete(sizes)) => {
                sizes.iter().map(|it| (it.width(), it.height())).collect()
            }
            Ok(FrameSizes::Stepwise(any) | FrameSizes::Continuous(any)) => {
                let near = |least: u32, most: u32, step: u32, wanted: u32| {
                    let wanted = wanted.clamp(least, most.max(least));
                    wanted - (wanted - least) % step.max(1)
                };
                let width = near(any.min_width(), any.max_width(), any.step_width(), 1280);
                vec![(width, near(any.min_height(), any.max_height(), any.step_height(), 720))]
            }
            Err(_) => Vec::new(),
        };
        for size in sizes {
            let per_second = match device.frame_intervals(what, size.0, size.1) {
                Ok(FrameIntervals::Discrete(all)) => {
                    let rates = all.iter().map(|it| rate(*it.fract()));
                    // The least that's enough, or the most there is.
                    let (enough, less): (Vec<_>, Vec<_>) = rates.partition(|it| *it >= 29.9);
                    let least = enough.into_iter().min_by(f64::total_cmp);
                    least.or(less.into_iter().max_by(f64::total_cmp)).unwrap_or(30.)
                }
                Ok(FrameIntervals::Stepwise(any) | FrameIntervals::Continuous(any)) => {
                    30_f64.min(rate(*any.min()))
                }
                // It doesn't say.
                Err(_) => 30.,
            };
            modes.push(Mode { size, per_second, what });
        }
    }
    best(modes, &KINDS.map(|(what, _)| what))
}

fn rate(between: Fract) -> f64 {
    f64::from(between.denominator()) / f64::from(between.numerator().max(1))
}

pub(crate) struct Open {
    stream: ReadStream,
    coming: Coming,
    room: Room,
    last: Instant,
}

/// The chosen one if it's there, or else the first that works.
pub(crate) fn open(chosen: Option<&str>) -> Result<Open, Error> {
    let (mut all, mut trouble) = all();
    all.sort_by_key(|(camera, _)| Some(camera.id.as_str()) != chosen);
    for (_, device) in all {
        match film(device) {
            Ok(open) => return Ok(open),
            // Of the one that was meant.
            Err(error) => trouble = trouble.or(Some(why(&error))),
        }
    }
    Err(trouble.unwrap_or(Error::NoCamera))
}

fn film(device: Device) -> io::Result<Open> {
    let Mode { size, per_second, what } = mode(&device).ok_or(io::ErrorKind::Unsupported)?;
    let capture = device.video_capture(PixFormat::new(size.0, size.1, what))?;
    // Some can't be told, and film as they do.
    let _ = capture.set_frame_interval(Fract::new(1000, (per_second * 1000.).round() as u32));
    let is = capture.format();
    // It may have been changed to another.
    let (_, kind) = KINDS
        .into_iter()
        .find(|(what, _)| *what == is.pixel_format())
        .ok_or(io::ErrorKind::Unsupported)?;
    let coming =
        Coming { kind, size: (is.width(), is.height()), row: is.bytes_per_line() as usize };
    Ok(Open { stream: capture.into_stream()?, coming, room: Room::default(), last: Instant::now() })
}

impl Source for Open {
    fn next(&mut self, on_picture: &mut dyn FnMut(Picture<'_>)) -> Result<bool, Error> {
        let mut waits = [PollFd::new(&self.stream, PollFlags::IN)];
        let is_there = match poll(&mut waits, Some(&WAIT)) {
            Ok(count) => count > 0,
            Err(Errno::INTR) => false,
            Err(error) => return Err(why(&error.into())),
        };
        let mut has_come = false;
        if is_there {
            let taken = self.stream.dequeue(|bytes| {
                // Half of one, as when it has just been turned on, is left out.
                let picture = self.room.picture(self.coming, &bytes).filter(|_| !bytes.is_error());
                has_come = picture.is_some();
                picture.into_iter().for_each(on_picture);
                Ok(())
            });
            taken.map_err(|error| why(&error))?;
        }
        if has_come {
            self.last = Instant::now();
        } else if self.last.elapsed() > SILENT {
            return Err(Error::Other("no more pictures come".into()));
        }
        Ok(has_come)
    }
}
