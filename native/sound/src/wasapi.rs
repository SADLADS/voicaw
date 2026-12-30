//! Windows' own sound (WASAPI). It resamples for us, and what's on the default device moves along when another
//! becomes the default.

// Every call to Windows here: its objects are kept by the thread that uses them, and what they point at
// outlives the call.
#![allow(unsafe_code)]

use std::mem::ManuallyDrop;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{
    E_ACCESSDENIED, ERROR_FILE_NOT_FOUND, ERROR_NOT_FOUND, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_E_DEVICE_INVALIDATED,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync, DEVICE_STATE_ACTIVE,
    DEVINTERFACE_AUDIO_CAPTURE, DEVINTERFACE_AUDIO_RENDER, EDataFlow,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX, eCapture, eConsole, eRender,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{
    BLOB, CLSCTX_ALL, CoCreateInstance, CoIncrementMTAUsage, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, SetEvent,
    WaitForMultipleObjects,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{
    GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, PWSTR, Ref, implement, w,
};

use crate::devices::{Device, Devices, Error, Hear, Host, Play, Stream};
use crate::shared::{HearOthers, Whose};
use crate::{RATE, SILENCE};

pub(crate) struct Wasapi;

/// The devices there are. Each thread asks for itself.
struct Endpoints(IMMDeviceEnumerator);

/// How much is given to the speakers before it's heard: less is a shorter delay, too little is gaps when the
/// computer's busy.
const PLAYED_AHEAD: Duration = Duration::from_millis(30);
/// Room for what a microphone hears while we're held up. Windows gives each 10 ms as it comes, so it's no delay
/// (Wine waits until it's full).
const ROOM: Duration = Duration::from_millis(100);
/// Windows should have something by then: if not, it's asked, and says if the device is gone.
const TURN: Duration = Duration::from_secs(1);
/// How long Windows may take to give a device, or to let go of it.
const PATIENCE: Duration = Duration::from_secs(10);
/// What the computer plays comes in pieces of 10 ms, and not at all when nothing's played.
const QUIET: Duration = Duration::from_millis(60);
/// Silence is put in up to this long ago, for sound that's late.
const LATE: Duration = Duration::from_millis(20);

impl From<windows::core::Error> for Error {
    fn from(error: windows::core::Error) -> Self {
        let none = [ERROR_NOT_FOUND, ERROR_FILE_NOT_FOUND].map(HRESULT::from);
        match error.code() {
            E_ACCESSDENIED => Self::NotAllowed,
            AUDCLNT_E_DEVICE_IN_USE => Self::Busy,
            AUDCLNT_E_DEVICE_INVALIDATED => Self::NoDevice,
            code if none.contains(&code) => Self::NoDevice,
            _ => Self::Other(error.into()),
        }
    }
}

impl Wasapi {
    pub(crate) fn new() -> Result<Self, Error> {
        // For the life of the program, so that no thread has to say it will use COM.
        unsafe { CoIncrementMTAUsage() }?;
        Ok(Self)
    }
}

impl Endpoints {
    fn new() -> windows::core::Result<Self> {
        Ok(Self(unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?))
    }

    fn listed(&self, kind: EDataFlow) -> Result<Vec<Device>, Error> {
        let all = unsafe { self.0.EnumAudioEndpoints(kind, DEVICE_STATE_ACTIVE) }?;
        let count = unsafe { all.GetCount() }?;
        // One may go while they're being looked at.
        Ok((0..count).filter_map(|at| about(&unsafe { all.Item(at) }.ok()?).ok()).collect())
    }

    /// The chosen device, if it's still there.
    fn chosen(&self, device: Option<&str>) -> Option<IMMDevice> {
        let device = unsafe { self.0.GetDevice(&HSTRING::from(device?)) }.ok()?;
        (unsafe { device.GetState() }.ok()? == DEVICE_STATE_ACTIVE).then_some(device)
    }

    fn client(&self, device: Option<&str>, usual: &GUID) -> Result<IAudioClient, Error> {
        match self.chosen(device) {
            Some(device) => Ok(unsafe { device.Activate(CLSCTX_ALL, None) }?),
            None => activated(&HSTRING::from(format!("{{{usual:?}}}")), None),
        }
    }
}

fn about(device: &IMMDevice) -> windows::core::Result<Device> {
    let id: PWSTR = unsafe { device.GetId() }?;
    let text = unsafe { id.to_string() };
    unsafe { CoTaskMemFree(Some(id.0.cast())) };
    let store = unsafe { device.OpenPropertyStore(STGM_READ) }?;
    let name = unsafe { store.GetValue(&PKEY_Device_FriendlyName) }?;
    Ok(Device { id: text?, name: name.to_string() })
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(
        &self,
        _: Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        // Nobody waits any more when it took too long.
        let _ = self.0.try_send(());
        Ok(())
    }
}

/// The way to a device that isn't one of those listed.
fn activated(
    path: &HSTRING,
    about: Option<AUDIOCLIENT_ACTIVATION_PARAMS>,
) -> Result<IAudioClient, Error> {
    let (done, wait) = sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(done).into();
    let mut about = about.map(Box::new);
    let variant = about.as_mut().map(|about| {
        let blob = BLOB {
            cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: (&raw mut **about).cast(),
        };
        let value = PROPVARIANT_0_0 {
            vt: VT_BLOB,
            Anonymous: PROPVARIANT_0_0_0 { blob },
            ..Default::default()
        };
        // Not cleared, which would free what's ours.
        ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 { Anonymous: ManuallyDrop::new(value) },
        })
    });
    let variant = variant.as_ref().map(|variant| &raw const **variant);
    let operation =
        unsafe { ActivateAudioInterfaceAsync(path, &IAudioClient::IID, variant, &handler) }?;
    if wait.recv_timeout(PATIENCE).is_err() {
        // Windows may still look at it.
        std::mem::forget(about);
        return Err(Error::Other(anyhow!("Windows didn't give the device")));
    }
    let mut result = HRESULT(0);
    let mut client: Option<IUnknown> = None;
    unsafe { operation.GetActivateResult(&mut result, &mut client) }?;
    result.ok()?;
    Ok(client.ok_or(Error::NoDevice)?.cast()?)
}

fn opened(client: &IAudioClient, channels: u16, flags: u32, room: Duration) -> Result<(), Error> {
    let size = channels * size_of::<f32>() as u16;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: channels,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * u32::from(size),
        nBlockAlign: size,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = flags
        | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // In units of 100 ns.
    let room = (room.as_nanos() / 100) as i64;
    unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, room, 0, &format, None) }?;
    Ok(())
}

/// One of Windows' events. Set, one wait sees it.
fn event() -> windows::core::Result<OwnedHandle> {
    let event = unsafe { CreateEventW(None, false, false, None) }?;
    // SAFETY: it's new, and ours.
    Ok(unsafe { OwnedHandle::from_raw_handle(event.0) })
}

fn handle(event: &OwnedHandle) -> HANDLE {
    HANDLE(event.as_raw_handle())
}

/// A stream's thread, for as long as the stream's kept.
struct Running {
    stop: Arc<OwnedHandle>,
    stopped: Receiver<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = unsafe { SetEvent(handle(&self.stop)) };
        // So that nothing's heard after, and whoever opens the device next finds it free. Not for ever:
        // a driver that hangs mustn't hang the app.
        let _ = self.stopped.recv_timeout(Duration::from_millis(500));
    }
}

/// What a stream does each time there's something to hear or room to play, or after `every` without either.
type Turn = Box<dyn FnMut() -> windows::core::Result<()>>;

/// On a thread of its own: `open` gives a client that's ready to start, and what to do each turn.
fn run(
    every: Duration,
    open: impl FnOnce() -> Result<(IAudioClient, Turn), Error> + Send + 'static,
) -> Result<Stream, Error> {
    let stop = Arc::new(event()?);
    let (opened, wait) = sync_channel::<Result<(), Error>>(1);
    let (stopping, stopped) = sync_channel::<()>(0);
    let asked = stop.clone();
    let body = move || {
        // Dropped when all else is.
        let _stopping = stopping;
        let started = || -> Result<_, Error> {
            let (client, turn) = open()?;
            let ready = event()?;
            unsafe { client.SetEventHandle(handle(&ready)) }?;
            unsafe { client.Start() }?;
            Ok((client, turn, ready))
        };
        let (client, mut turn, ready) = match started() {
            Ok(started) => started,
            Err(error) => return drop(opened.send(Err(error))),
        };
        let _ = opened.send(Ok(()));
        // Ahead of everything that isn't sound. Without, there may be gaps when the computer's busy.
        let mut task = 0;
        let ahead = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task) };
        let events = [handle(&asked), handle(&ready)];
        let every = every.as_millis() as u32;
        while unsafe { WaitForMultipleObjects(&events, false, every) } != WAIT_OBJECT_0 {
            if turn().is_err() {
                break;
            }
        }
        if let Ok(ahead) = ahead {
            let _ = unsafe { AvRevertMmThreadCharacteristics(ahead) };
        }
        let _ = unsafe { client.Stop() };
    };
    let started = thread::Builder::new().name("sound".into()).spawn(body);
    started.map_err(|error| Error::Other(error.into()))?;
    wait.recv_timeout(2 * PATIENCE).map_err(|error| Error::Other(error.into()))??;
    Ok(Box::new(Running { stop, stopped }))
}

/// Everything it has for us. Samples are `f32` or two of them.
fn taken<Sample: Copy>(
    capture: &IAudioCaptureClient,
    silence: Sample,
    quiet: &mut Vec<Sample>,
    mut hear: impl FnMut(&[Sample]),
) -> windows::core::Result<()> {
    while unsafe { capture.GetNextPacketSize() }? > 0 {
        let (mut data, mut length, mut flags) = (std::ptr::null_mut(), 0, 0);
        unsafe { capture.GetBuffer(&mut data, &mut length, &mut flags, None, None) }?;
        let count = length as usize;
        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
            quiet.clear();
            quiet.resize(count, silence);
            hear(quiet);
        } else {
            // SAFETY: as many of them as it says, in the format asked for, until they're given back.
            hear(unsafe { std::slice::from_raw_parts(data.cast(), count) });
        }
        unsafe { capture.ReleaseBuffer(length) }?;
    }
    Ok(())
}

impl Host for Wasapi {
    fn devices(&self) -> Result<Devices, Error> {
        let endpoints = Endpoints::new()?;
        let usual = |kind| {
            let device = unsafe { endpoints.0.GetDefaultAudioEndpoint(kind, eConsole) }.ok()?;
            Some(about(&device).ok()?.name)
        };
        Ok(Devices {
            microphones: endpoints.listed(eCapture)?,
            speakers: endpoints.listed(eRender)?,
            default_microphone: usual(eCapture),
            default_speakers: usual(eRender),
        })
    }

    fn hear(&self, device: Option<&str>, mut hear: Hear) -> Result<Stream, Error> {
        let device = device.map(str::to_owned);
        run(TURN, move || {
            let client =
                Endpoints::new()?.client(device.as_deref(), &DEVINTERFACE_AUDIO_CAPTURE)?;
            opened(&client, 1, 0, ROOM)?;
            let capture: IAudioCaptureClient = unsafe { client.GetService() }?;
            let mut quiet = Vec::new();
            Ok((client, Box::new(move || taken(&capture, 0., &mut quiet, &mut hear))))
        })
    }

    fn play(&self, device: Option<&str>, mut play: Play) -> Result<Stream, Error> {
        let device = device.map(str::to_owned);
        run(TURN, move || {
            let client = Endpoints::new()?.client(device.as_deref(), &DEVINTERFACE_AUDIO_RENDER)?;
            opened(&client, 2, 0, PLAYED_AHEAD)?;
            let room = unsafe { client.GetBufferSize() }?;
            let after = unsafe { client.GetStreamLatency() }?.max(0) as u64;
            let after = Duration::from_nanos(after * 100);
            let render: IAudioRenderClient = unsafe { client.GetService() }?;
            let asked = client.clone();
            let turn = move || {
                let waiting = unsafe { asked.GetCurrentPadding() }?;
                let count = room.saturating_sub(waiting);
                if count == 0 {
                    return Ok(());
                }
                let data: *mut [f32; 2] = unsafe { render.GetBuffer(count) }?.cast();
                // SAFETY: as many as were asked for, in the format asked for, until they're given back.
                // Zeros first, as what's in it is anything.
                let samples = unsafe {
                    data.write_bytes(0, count as usize);
                    std::slice::from_raw_parts_mut(data, count as usize)
                };
                let ahead = Duration::from_secs(1) * waiting / RATE;
                play(samples, ahead + after);
                unsafe { render.ReleaseBuffer(count, 0) }
            };
            Ok((client, Box::new(turn)))
        })
    }

    fn is_there(&self) -> bool {
        true
    }
}

/// Windows 10 2004 or later: before it the call's own voices couldn't be left out.
pub(crate) fn can_hear_others() -> bool {
    windows_version::OsVersion::current().build >= 19041
}

/// What other programs play, where that can be.
pub(crate) fn hear_others(whose: Whose, mut hear: HearOthers) -> Result<Stream, Error> {
    // For COM.
    Wasapi::new()?;
    let (process, mode) = match whose {
        Whose::Program(process) => (process, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE),
        Whose::AllButOurs => {
            (std::process::id(), PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE)
        }
    };
    run(LATE, move || {
        let about = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: process,
                    ProcessLoopbackMode: mode,
                },
            },
        };
        let path: PCWSTR = VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK;
        let client = activated(&HSTRING::from_wide(unsafe { path.as_wide() }), Some(about))?;
        opened(&client, 2, AUDCLNT_STREAMFLAGS_LOOPBACK, ROOM)?;
        let capture: IAudioCaptureClient = unsafe { client.GetService() }?;
        let (started, mut heard, mut quiet) = (Instant::now(), 0, Vec::new());
        let turn = move || {
            taken(&capture, SILENCE, &mut quiet, |samples| {
                heard += samples.len();
                hear(samples);
            })?;
            // Nothing's played: silence, so that it keeps time.
            let samples = |time: Duration| (time.as_secs_f64() * f64::from(RATE)) as usize;
            let due = samples(started.elapsed());
            if due > heard + samples(QUIET) {
                let missing = due - samples(LATE) - heard;
                quiet.clear();
                quiet.resize(missing, SILENCE);
                hear(&quiet);
                heard += missing;
            }
            Ok(())
        };
        Ok((client, Box::new(turn)))
    })
}
