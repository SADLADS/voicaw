//! The system's own sound through `cpal`: WASAPI on Windows, ALSA on a Linux without a sound server.

use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, StreamConfig};

use crate::devices::{Device, Devices, Error, Hear, Host, Play, Stream};
use crate::{RATE, locked};

pub(crate) struct System(cpal::Host);

impl From<cpal::Error> for Error {
    fn from(error: cpal::Error) -> Self {
        match error.kind() {
            ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => Self::NoDevice,
            ErrorKind::PermissionDenied => Self::NotAllowed,
            ErrorKind::DeviceBusy => Self::Busy,
            _ => Self::Other(error.into()),
        }
    }
}

impl System {
    pub(crate) fn new() -> Self {
        Self(cpal::default_host())
    }

    fn chosen(&self, device: Option<&str>) -> Option<cpal::Device> {
        self.0.device_by_id(&device?.parse().ok()?)
    }
}

/// ALSA lists each sound card in a dozen ways: only the one that converts whatever it's given.
fn listed(devices: impl Iterator<Item = cpal::Device>) -> Vec<Device> {
    devices
        .filter_map(|device| {
            Some(Device { id: device.id().ok()?.to_string(), name: device.to_string() })
        })
        .filter(|device| !device.id.starts_with("alsa:") || device.id.starts_with("alsa:plughw:"))
        .collect()
}

fn config(channels: u16) -> StreamConfig {
    StreamConfig { channels, sample_rate: RATE, buffer_size: BufferSize::Default }
}

/// Whether the stream's over: some errors are only a gap, or that it moved to another device.
fn is_over(error: &cpal::Error) -> bool {
    !matches!(error.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged)
}

impl Host for System {
    fn devices(&self) -> Result<Devices, Error> {
        let name = |device: Option<cpal::Device>| device.map(|device| device.to_string());
        Ok(Devices {
            microphones: listed(self.0.input_devices()?),
            speakers: listed(self.0.output_devices()?),
            default_microphone: name(self.0.default_input_device()),
            default_speakers: name(self.0.default_output_device()),
        })
    }

    fn hear(&self, device: Option<&str>, hear: Hear) -> Result<Stream, Error> {
        let device =
            self.chosen(device).or_else(|| self.0.default_input_device()).ok_or(Error::NoDevice)?;
        // Taken away when the stream's over, which is how the other end finds out.
        let hear = Arc::new(Mutex::new(Some(hear)));
        let over = hear.clone();
        let stream = device.build_input_stream(
            config(1),
            move |samples: &[f32], _| {
                if let Some(hear) = locked(&hear).as_mut() {
                    hear(samples);
                }
            },
            move |error| {
                if is_over(&error) {
                    locked(&over).take();
                }
            },
            None,
        )?;
        stream.play()?;
        Ok(Box::new(stream))
    }

    fn play(&self, device: Option<&str>, play: Play) -> Result<Stream, Error> {
        let device = self
            .chosen(device)
            .or_else(|| self.0.default_output_device())
            .ok_or(Error::NoDevice)?;
        let play = Arc::new(Mutex::new(Some(play)));
        let over = play.clone();
        let stream = device.build_output_stream(
            config(2),
            move |samples: &mut [f32], _| {
                samples.fill(0.);
                if let Some(play) = locked(&play).as_mut() {
                    play(samples.as_chunks_mut().0);
                }
            },
            move |error| {
                if is_over(&error) {
                    locked(&over).take();
                }
            },
            None,
        )?;
        stream.play()?;
        Ok(Box::new(stream))
    }

    fn is_there(&self) -> bool {
        true
    }
}
