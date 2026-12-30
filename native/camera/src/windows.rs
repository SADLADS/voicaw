//! Cameras on Windows: Media Foundation, which also makes of what they send what a call does.

// Every call to Windows here: what's given to them outlives the call.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;
use std::slice;
use std::sync::OnceLock;

use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};

use windows::Win32::Foundation::{E_ACCESSDENIED, ERROR_SHARING_VIOLATION};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaSource, IMFMediaType, IMFSourceReader, IMFSourceReaderEx,
    MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_E_HW_MFT_FAILED_START_STREAMING,
    MF_E_INVALIDMEDIATYPE, MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED,
    MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MF_VERSION, MFMediaType_Video,
    MFSTARTUP_LITE, MFVideoFormat_MJPG, MFVideoFormat_NV12, MFVideoFormat_RGB24,
    MFVideoFormat_RGB32, MFVideoFormat_UYVY, MFVideoFormat_YUY2, MFVideoInterlace_Progressive,
};
use windows::Win32::System::Com::{CoIncrementMTAUsage, CoTaskMemFree};
use windows::core::{
    Error as Failure, GUID, HRESULT, HSTRING, Interface, PCWSTR, PWSTR, Result as Done,
};

use crate::choose::{Mode, best};
use crate::{Camera, Error, Filming, Picture, Seen, Source};

/// The easiest first.
const KINDS: [GUID; 6] = [
    MFVideoFormat_NV12,
    MFVideoFormat_YUY2,
    MFVideoFormat_UYVY,
    MFVideoFormat_RGB32,
    MFVideoFormat_RGB24,
    MFVideoFormat_MJPG,
];
/// The reader's own name for the stream we want.
const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

impl From<Failure> for Error {
    fn from(error: Failure) -> Self {
        let taken = HRESULT::from_win32(ERROR_SHARING_VIOLATION.0);
        match error.code() {
            E_ACCESSDENIED => Self::NotAllowed,
            MF_E_HW_MFT_FAILED_START_STREAMING | MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED => {
                Self::Busy
            }
            code if code == taken => Self::Busy,
            MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED => Self::NoCamera,
            _ => Self::Other(error.to_string()),
        }
    }
}

/// A list of devices, each ours to let go, as is the list.
type Devices = *mut Option<IMFActivate>;

/// What Media Foundation has besides its objects. It's looked for when it's needed: some Windows (the "N" ones) come
/// without it, and the app has to start there too.
struct Media {
    attributes: unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT,
    kind: unsafe extern "system" fn(*mut Option<IMFMediaType>) -> HRESULT,
    devices: unsafe extern "system" fn(*mut c_void, *mut Devices, *mut u32) -> HRESULT,
    read: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut Reader) -> HRESULT,
    read_file: unsafe extern "system" fn(PCWSTR, *mut c_void, *mut Reader) -> HRESULT,
}

type Reader = Option<IMFSourceReader>;

impl Media {
    /// For the life of the program.
    fn get() -> Result<&'static Self, Error> {
        static MEDIA: OnceLock<Result<Media, Error>> = OnceLock::new();
        MEDIA.get_or_init(Self::start).as_ref().map_err(Clone::clone)
    }

    fn start() -> Result<Self, Error> {
        // So that no thread has to say it will use COM.
        unsafe { CoIncrementMTAUsage() }?;
        // Without it there's no camera for us either.
        let load = |name| {
            // SAFETY: the system's own, from its own folder.
            unsafe { Library::load_with_flags(name, LOAD_LIBRARY_SEARCH_SYSTEM32) }
                .map_err(|_| Error::NoCamera)
        };
        let (platform, whole, reading) =
            (load("mfplat.dll")?, load("mf.dll")?, load("mfreadwrite.dll")?);
        let missing = |_| Error::NoCamera;
        // SAFETY: they're as Windows describes them, and stay, as the libraries are never let go.
        let media = unsafe {
            let start = platform
                .get::<unsafe extern "system" fn(u32, u32) -> HRESULT>(b"MFStartup")
                .map_err(missing)?;
            start(MF_VERSION, MFSTARTUP_LITE).ok()?;
            Self {
                attributes: *platform.get(b"MFCreateAttributes").map_err(missing)?,
                kind: *platform.get(b"MFCreateMediaType").map_err(missing)?,
                devices: *whole.get(b"MFEnumDeviceSources").map_err(missing)?,
                read: *reading.get(b"MFCreateSourceReaderFromMediaSource").map_err(missing)?,
                read_file: *reading.get(b"MFCreateSourceReaderFromURL").map_err(missing)?,
            }
        };
        let _ = [platform, whole, reading].map(std::mem::forget);
        Ok(media)
    }

    fn attributes(&self) -> Done<IMFAttributes> {
        made(|to| unsafe { (self.attributes)(to, 1) })
    }

    /// For a reader that makes of what comes what we ask for.
    fn changing(&self) -> Done<IMFAttributes> {
        let how = self.attributes()?;
        unsafe { how.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1) }?;
        Ok(how)
    }

    fn devices(&self) -> Done<Vec<IMFActivate>> {
        let wanted = self.attributes()?;
        let films = &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID;
        unsafe { wanted.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, films) }?;
        let (mut found, mut count) = (null_mut(), 0);
        unsafe { (self.devices)(wanted.as_raw(), &mut found, &mut count) }.ok()?;
        if found.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: it's as long as it says.
        let taken = unsafe { slice::from_raw_parts_mut(found, count as usize) };
        let all = taken.iter_mut().filter_map(Option::take).collect();
        unsafe { CoTaskMemFree(Some(found.cast())) };
        Ok(all)
    }
}

fn made<T>(make: impl FnOnce(*mut Option<T>) -> HRESULT) -> Done<T> {
    let mut made = None;
    make(&mut made).ok()?;
    made.ok_or_else(Failure::empty)
}

fn words(device: &IMFActivate, what: &GUID) -> Option<String> {
    let (mut text, mut length) = (PWSTR::null(), 0);
    unsafe { device.GetAllocatedString(what, &mut text, &mut length) }.ok()?;
    let words = unsafe { text.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    words
}

fn id(device: &IMFActivate) -> Option<String> {
    words(device, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)
}

pub(crate) fn cameras() -> Vec<Camera> {
    let all = Media::get().ok().and_then(|it| it.devices().ok()).unwrap_or_default();
    let about = |device: &IMFActivate| {
        let name = words(device, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)?;
        Some(Camera { id: id(device)?, name })
    };
    all.iter().filter_map(about).collect()
}

pub(crate) struct Open {
    reader: IMFSourceReader,
    size: (u32, u32),
    /// A camera is to be told that it's over.
    source: Option<IMFMediaSource>,
}

impl Drop for Open {
    fn drop(&mut self) {
        if let Some(source) = &self.source {
            let _ = unsafe { source.Shutdown() };
        }
    }
}

/// The chosen one if it's there, or else the first that works.
pub(crate) fn open(chosen: Option<&str>) -> Result<Open, Error> {
    let media = Media::get()?;
    let mut all = media.devices()?;
    all.sort_by_key(|device| id(device).as_deref() != chosen);
    let mut trouble = None;
    for device in all {
        match film(media, &device) {
            Ok(open) => return Ok(open),
            // Of the one that was meant.
            Err(error) => trouble = trouble.or(Some(error.into())),
        }
    }
    Err(trouble.unwrap_or(Error::NoCamera))
}

fn film(media: &Media, device: &IMFActivate) -> Done<Open> {
    let source: IMFMediaSource = unsafe { device.ActivateObject() }?;
    let shut = source.clone();
    let opened = media.changing().and_then(|how| {
        let (from, how) = (source.as_raw(), how.as_raw());
        let reader = made(|to| unsafe { (media.read)(from, how, to) })?;
        Open::new(media, reader, Some(source))
    });
    if opened.is_err() {
        let _ = unsafe { shut.Shutdown() };
    }
    opened
}

/// Two numbers in one, the first in the upper half.
fn both(of: &IMFMediaType, what: &GUID) -> Option<(u32, u32)> {
    let both = unsafe { of.GetUINT64(what) }.ok()?;
    Some(((both >> 32) as u32, both as u32))
}

impl Open {
    fn new(media: &Media, reader: IMFSourceReader, source: Option<IMFMediaSource>) -> Done<Self> {
        let native = (0..).map_while(|at| unsafe { reader.GetNativeMediaType(STREAM, at) }.ok());
        let native: Vec<IMFMediaType> = native.collect();
        let modes = native.iter().enumerate().filter_map(|(at, one)| {
            let kind = unsafe { one.GetGUID(&MF_MT_SUBTYPE) }.ok()?;
            let (count, seconds) = both(one, &MF_MT_FRAME_RATE).unwrap_or((30, 1));
            let per_second = f64::from(count) / f64::from(seconds.max(1));
            let size = both(one, &MF_MT_FRAME_SIZE)?;
            // Which of them it is comes along beside what it is.
            Some((at, Mode { size, per_second, what: kind }))
        });
        let modes: Vec<_> = modes.collect();
        let unknown = || Failure::from(MF_E_INVALIDMEDIATYPE);
        let mode = best(modes.iter().map(|(_, mode)| *mode), &KINDS).ok_or_else(unknown)?;
        let (at, _) = modes.iter().find(|(_, one)| *one == mode).ok_or_else(unknown)?;
        let whole: IMFSourceReaderEx = reader.cast()?;
        unsafe { whole.SetNativeMediaType(STREAM, &native[*at]) }?;
        let size = (mode.size.0 & !1, mode.size.1 & !1);
        let wanted = made(|to| unsafe { (media.kind)(to) })?;
        unsafe {
            wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            wanted.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            wanted.SetUINT64(&MF_MT_FRAME_SIZE, u64::from(size.0) << 32 | u64::from(size.1))?;
            reader.SetCurrentMediaType(STREAM, None, &wanted)?;
        }
        Ok(Self { reader, size, source })
    }
}

impl Source for Open {
    /// Waits as long as the camera takes: it's shut from elsewhere if that's too long.
    fn next(&mut self, on_picture: &mut dyn FnMut(Picture<'_>)) -> Result<bool, Error> {
        let (mut flags, mut sample) = (0, None);
        let (told, given) = (Some(&raw mut flags), Some(&raw mut sample));
        unsafe { self.reader.ReadSample(STREAM, 0, None, told, None, given) }?;
        if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
            return Err(Error::NoCamera);
        }
        // None: it only told of something, such as that others are about to come.
        let Some(sample) = sample else { return Ok(false) };
        let buffer = unsafe { sample.ConvertToContiguousBuffer() }?;
        let (mut start, mut length) = (null_mut(), 0);
        unsafe { buffer.Lock(&mut start, None, Some(&mut length)) }?;
        // SAFETY: that many are there until it's unlocked.
        let bytes = unsafe { slice::from_raw_parts(start, length as usize) };
        // Without anything between the rows, as it's in one piece.
        let row = self.size.0 as usize;
        let split = bytes.split_at_checked(row * self.size.1 as usize);
        let whole = split.filter(|(brightness, colour)| colour.len() >= brightness.len() / 2);
        if let Some((brightness, colour)) = whole {
            on_picture(Picture { size: self.size, brightness, colour, row });
        }
        let has_come = whole.is_some();
        unsafe { buffer.Unlock() }?;
        Ok(has_come)
    }
}

/// A file with pictures as if it were a camera, for tests: the computers they run on have none.
#[doc(hidden)]
pub fn film_file(
    file: &Path,
    on_seen: impl FnMut(Seen<'_>) + Send + 'static,
) -> Result<Filming, Error> {
    let file = HSTRING::from(file);
    let open = move || {
        let media = Media::get()?;
        let how = media.changing()?;
        let name = PCWSTR(file.as_ptr());
        let reader = made(|to| unsafe { (media.read_file)(name, how.as_raw(), to) })?;
        Ok(Open::new(media, reader, None)?)
    };
    Filming::with(open, on_seen)
}
