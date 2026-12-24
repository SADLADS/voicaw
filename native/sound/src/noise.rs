//! The two noise suppressors, on this device: RNNoise (Standard) and DeepFilterNet 3 (Strong).

use anyhow::Result;
use df::tract::{DfParams, DfTract, Plans, RuntimeParams};
use ndarray::{ArrayView2, ArrayViewMut2};
use nnnoiseless::DenoiseState;

use crate::{FRAME, Frame};

/// RNNoise, a small network that also says how likely it is that somebody's speaking.
pub(crate) struct Rnnoise {
    state: Box<DenoiseState<'static>>,
    /// Far too quiet to hear, added to every frame: in exact silence the numbers inside get so small that
    /// processors take a hundred times longer over them (jneem/nnnoiseless#43).
    whisper: Frame,
}

/// It works on 16-bit values. `nnnoiseless` hears everything twice as loud as RNNoise does (its
/// transform isn't scaled down as much), which changes what the network makes of it: so half as loud.
const LOUDNESS: f32 = 32767. / 2.;
const WHISPER: f32 = 0.001;

impl Rnnoise {
    pub(crate) fn new() -> Self {
        // Any noise will do (xorshift).
        let mut seed = 1_u32;
        let whisper = std::array::from_fn(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32 - 0.5) * WHISPER
        });
        Self { state: DenoiseState::new(), whisper }
    }

    /// The frame without its noise, and how likely it is to be speech (0 to 1).
    pub(crate) fn process(&mut self, frame: &Frame) -> (Frame, f64) {
        let input: Frame = std::array::from_fn(|i| frame[i] * LOUDNESS + self.whisper[i]);
        let mut output = [0.; FRAME];
        let speech = self.state.process_frame(&mut output, &input);
        (output.map(|sample| sample / LOUDNESS), f64::from(speech))
    }
}

/// DeepFilterNet 3, a much bigger network: about 1 ms of work for each 10 ms, and 35 MB.
pub(crate) struct DeepFilter(DfTract);

/// DeepFilterNet ready to start, which it does on the thread that uses it.
pub(crate) struct LoadedDeepFilter(Plans);

/// As much of the noise as it can.
fn parameters() -> RuntimeParams {
    RuntimeParams::default_with_ch(1).with_atten_lim(100.)
}

impl LoadedDeepFilter {
    /// Takes about a third of a second.
    pub(crate) fn load() -> Result<Self> {
        Ok(Self(Plans::new(DfParams::default(), &parameters())?))
    }

    pub(crate) fn start(self) -> Result<DeepFilter> {
        Ok(DeepFilter(DfTract::new(self.0, &parameters())?))
    }
}

impl DeepFilter {
    /// Takes the noise out of the frame. The frame's as it was if that fails.
    pub(crate) fn process(&mut self, frame: &mut Frame) -> Result<()> {
        let mut output = [0.; FRAME];
        self.0.process(
            ArrayView2::from_shape((1, FRAME), &*frame)?,
            ArrayViewMut2::from_shape((1, FRAME), &mut output)?,
        )?;
        *frame = output;
        Ok(())
    }
}
