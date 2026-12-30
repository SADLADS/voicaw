//! Opus, for what's recorded here: `libopus` itself, translated to Rust. (A C one would be a second copy beside the one
//! in calls' WebRTC, with the same names.)

// The library's functions take pointers, as C's do. The encoder is only ever used through `Encoder`, which owns it, and
// every buffer is a slice whose length goes along.
#![allow(unsafe_code)]

use std::ptr::NonNull;

use unsafe_libopus::{
    OPUS_APPLICATION_AUDIO, OPUS_GET_LOOKAHEAD_REQUEST, OPUS_OK, OPUS_SET_BITRATE_REQUEST,
    OpusEncoder, opus_encode_float, opus_encoder_create, opus_encoder_ctl_impl,
    opus_encoder_destroy, varargs,
};

use crate::RATE;

/// Samples in a packet: 20 ms.
pub(crate) const PACKET: usize = RATE as usize / 50;
/// As many bytes as a packet of one piece can have.
const MOST: usize = 1275;

pub(crate) struct Encoder(NonNull<OpusEncoder>);

// SAFETY: it's memory of its own, tied to no thread, and only used through `&mut`.
unsafe impl Send for Encoder {}

impl Encoder {
    /// One channel, `bits` a second.
    pub fn new(bits: i32) -> Option<Self> {
        let mut error = OPUS_OK;
        // SAFETY: `error` outlives the call; what comes back is ours to destroy.
        let made =
            unsafe { opus_encoder_create(RATE as i32, 1, OPUS_APPLICATION_AUDIO, &mut error) };
        let encoder = Self(NonNull::new(made).filter(|_| error == OPUS_OK)?);
        // SAFETY: the encoder is there, and this request takes one number.
        let set = unsafe {
            opus_encoder_ctl_impl(encoder.0.as_ptr(), OPUS_SET_BITRATE_REQUEST, varargs![bits])
        };
        (set == OPUS_OK).then_some(encoder)
    }

    /// How many samples late everything comes out.
    pub fn late_by(&mut self) -> usize {
        let mut late = 0;
        // SAFETY: the encoder is there, and this request takes one place for a number.
        unsafe {
            opus_encoder_ctl_impl(self.0.as_ptr(), OPUS_GET_LOOKAHEAD_REQUEST, varargs![&mut late]);
        }
        usize::try_from(late).unwrap_or(0)
    }

    pub fn encode(&mut self, sound: &[f32; PACKET]) -> Option<Vec<u8>> {
        let mut packet = vec![0; MOST];
        // SAFETY: the encoder is there, `sound` has as many samples as it's told, and `packet` room for as many bytes.
        let length = unsafe {
            opus_encode_float(
                self.0.as_ptr(),
                sound.as_ptr(),
                PACKET as i32,
                packet.as_mut_ptr(),
                MOST as i32,
            )
        };
        packet.truncate(usize::try_from(length).ok().filter(|length| *length > 0)?);
        Some(packet)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: it's ours, and nothing uses it after.
        unsafe { opus_encoder_destroy(self.0.as_ptr()) }
    }
}
