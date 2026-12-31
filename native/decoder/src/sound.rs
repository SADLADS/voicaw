//! Decoding sound, and making it all alike.

use std::collections::VecDeque;
use std::f32::consts::SQRT_2;

use rsmpeg::avcodec::{AVCodec, AVCodecContext, AVPacket};
use rsmpeg::avformat::AVStreamRef;
use rsmpeg::avutil::{AVChannelLayout, AVFrame};
use rsmpeg::ffi;
use rsmpeg::swresample::SwrContext;
use voicaw_video::RATE;

use crate::source::{Time, time};

pub struct Sound {
    pub index: usize,
    clock: ffi::AVRational,
    decoder: AVCodecContext,
    /// Makes it 48,000 a second and stereo, and what it was made for: a file can change halfway.
    alike: Option<(SwrContext, (i32, i32, i32))>,
    /// Nothing before this is wanted.
    from: Time,
    /// When the next is, if it doesn't say.
    next: Time,
}

/// Left and right.
const CHANNELS: usize = 2;
const SAMPLE: usize = size_of::<f32>() * CHANNELS;

impl Sound {
    pub fn open(index: usize, stream: &AVStreamRef<'_>) -> Option<Self> {
        let parameters = stream.codecpar();
        let mut decoder = AVCodecContext::new(&*AVCodec::find_decoder(parameters.codec_id)?);
        decoder.apply_codecpar(&parameters).ok()?;
        decoder.set_pkt_timebase(stream.time_base);
        decoder.open(None).ok()?;
        Some(Self { index, clock: stream.time_base, decoder, alike: None, from: 0, next: 0 })
    }

    pub fn restart(&mut self, from: Time) {
        self.decoder.flush_buffers();
        self.alike = None;
        self.from = from;
        self.next = from;
    }

    /// When what comes next is.
    pub fn next(&self) -> Time {
        self.next
    }

    /// `None` at the end. What's damaged is left out.
    pub fn give(
        &mut self,
        packet: Option<&AVPacket>,
        start: Time,
        ready: &mut VecDeque<(Time, Vec<u8>)>,
    ) {
        let _ = self.decoder.send_packet(packet);
        while let Ok(frame) = self.decoder.receive_frame() {
            let at = time(frame.best_effort_timestamp, self.clock);
            let at = at.map_or(self.next, |at| at - start);
            if let Some(mut samples) = self.make_alike(&frame) {
                let count = |time: Time| time.max(0) as u64 * u64::from(RATE) / 1_000_000;
                let length = (samples.len() / SAMPLE) as i64 * 1_000_000 / i64::from(RATE);
                self.next = at + length;
                let early = count(self.from - at) as usize * SAMPLE;
                if early >= samples.len() {
                    continue;
                }
                samples.drain(..early);
                ready.push_back((at.max(self.from), samples));
            }
        }
    }

    fn make_alike(&mut self, frame: &AVFrame) -> Option<Vec<u8>> {
        let layout = frame.ch_layout();
        let kind = (frame.format, frame.sample_rate, layout.nb_channels);
        if self.alike.as_ref().is_none_or(|(_, made_for)| *made_for != kind) {
            let stereo = AVChannelLayout::from_nb_channels(CHANNELS as i32);
            let mut alike = SwrContext::new(
                &stereo,
                ffi::AV_SAMPLE_FMT_FLT,
                RATE as i32,
                &layout,
                frame.format,
                frame.sample_rate,
            )
            .ok()?;
            alike.init().ok()?;
            self.alike = Some((alike, kind));
        }
        let (alike, _) = self.alike.as_mut()?;
        let mut samples = vec![0; alike.get_out_samples(frame.nb_samples).max(0) as usize * SAMPLE];
        let count = convert(alike, frame, &mut samples)?;
        samples.truncate(count * SAMPLE);
        if frame.ch_layout().nb_channels == 1 {
            // As loud on both sides as it is, as browsers have it. It was made as loud in all.
            for sample in samples.as_chunks_mut().0 {
                *sample = (f32::from_ne_bytes(*sample) * SQRT_2).to_ne_bytes();
            }
        }
        Some(samples).filter(|samples| !samples.is_empty())
    }
}

/// How many were made, each for both sides.
#[allow(unsafe_code)]
fn convert(alike: &mut SwrContext, frame: &AVFrame, into: &mut [u8]) -> Option<usize> {
    let room = (into.len() / SAMPLE) as i32;
    let mut out = [into.as_mut_ptr()];
    // SAFETY: the converter was made for frames of this format, rate and number of channels (`make_alike`),
    // so it reads as many planes as the frame has, `nb_samples` long; and it writes one plane of at most
    // `room` samples, which `into` has room for.
    let made = unsafe {
        alike.convert(
            out.as_mut_ptr(),
            room,
            frame.extended_data.cast_const().cast(),
            frame.nb_samples,
        )
    };
    made.ok().map(|made| made.max(0) as usize)
}
