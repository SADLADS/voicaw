//! Videos for brighter screens than most (HDR, as phones film), made to fit ordinary ones. FFmpeg can, but
//! takes seconds to prepare for every size.
//!
//! White paper is 203 nits (ITU-R BT.2408), and anything up to 1,000 keeps its place above it, by the curve
//! Chromium uses (Reinhard's, extended).

use rsmpeg::ffi;

const WHITE: f32 = 203.;
const PEAK: f32 = 1000.;
/// Steps in the tables. Finer than the eye, and than 10-bit videos.
const STEPS: usize = 4096;

pub struct Bright {
    kind: ffi::AVColorTransferCharacteristic,
    /// What the number in the file means: light, 1 being white paper (or, for HLG, the most there is).
    light: Vec<f32>,
    /// HLG's says how bright a screen makes each brightness of the scene, by the root of that.
    screen: Option<Vec<f32>>,
    /// The number for a light of at most 1, by its root, as dark differences show most.
    number: Vec<u8>,
}

fn table<T>(value: impl Fn(f32) -> T) -> Vec<T> {
    (0..STEPS).map(|step| value(step as f32 / (STEPS - 1) as f32)).collect()
}

/// For 0 to 1.
fn look_up<T: Copy>(table: &[T], at: f32) -> T {
    table[((at * (STEPS - 1) as f32 + 0.5) as usize).min(STEPS - 1)]
}

/// SMPTE ST 2084.
fn pq(number: f32) -> f32 {
    let (m1, m2) = (0.159_301_76_f32, 78.84375_f32);
    let (c1, c2, c3) = (0.8359375_f32, 18.851_563_f32, 18.6875_f32);
    let power = number.powf(1. / m2);
    ((power - c1).max(0.) / (c2 - c3 * power)).powf(1. / m1) * 10_000. / WHITE
}

/// ARIB STD-B67: the scene's light.
fn hlg(number: f32) -> f32 {
    let (a, b, c) = (0.178_832_77_f32, 0.284_668_92_f32, 0.559_910_7_f32);
    if number <= 0.5 { number * number / 3. } else { (((number - c) / a).exp() + b) / 12. }
}

fn srgb(light: f32) -> f32 {
    if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1. / 2.4) - 0.055 }
}

impl Bright {
    /// None if it's an ordinary one.
    pub fn new(kind: ffi::AVColorTransferCharacteristic) -> Option<Self> {
        let (light, screen) = match kind {
            ffi::AVCOL_TRC_SMPTE2084 => (table(pq), None),
            ffi::AVCOL_TRC_ARIB_STD_B67 => {
                (table(hlg), Some(table(|root| (root * root).powf(0.2) * PEAK / WHITE)))
            }
            _ => return None,
        };
        let number = table(|root| (srgb(root * root) * 255. + 0.5) as u8);
        Some(Self { kind, light, screen, number })
    }

    pub fn is_for(&self, kind: ffi::AVColorTransferCharacteristic) -> bool {
        self.kind == kind
    }

    /// From red, green, blue and nothing, 16 bits each, to blue, green, red and 255.
    pub fn fit(&self, from: &[u8], to: &mut [u8]) {
        for (from, to) in from.as_chunks::<8>().0.iter().zip(to.as_chunks_mut::<4>().0) {
            let light = |at: usize| {
                self.light[usize::from(u16::from_le_bytes([from[at], from[at + 1]]) >> 4)]
            };
            let (red, green, blue) = (light(0), light(2), light(4));
            let screen = self.screen.as_ref().map_or(1., |screen| {
                let brightness = 0.2627 * red + 0.678 * green + 0.0593 * blue;
                look_up(screen, brightness.min(1.).sqrt())
            });
            // From BT.2020's colours to sRGB's.
            let new = [
                -0.018_2 * red - 0.100_6 * green + 1.118_7 * blue,
                -0.124_6 * red + 1.132_9 * green - 0.008_3 * blue,
                1.660_5 * red - 0.587_6 * green - 0.072_8 * blue,
            ]
            .map(|light| light.max(0.) * screen);
            let most = new[0].max(new[1]).max(new[2]);
            let peak = PEAK / WHITE;
            let less = (1. + most / (peak * peak)) / (1. + most);
            let [blue, green, red] =
                new.map(|light| look_up(&self.number, (light * less).min(1.).sqrt()));
            *to = [blue, green, red, 255];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey, or a colour, of so many nits.
    fn shown(kind: ffi::AVColorTransferCharacteristic, numbers: [f32; 3]) -> [u8; 4] {
        let from: Vec<u8> = numbers
            .into_iter()
            .chain([0.])
            .flat_map(|number| ((number * 65_535.) as u16).to_le_bytes())
            .collect();
        let mut to = [0; 4];
        Bright::new(kind).unwrap().fit(&from, &mut to);
        to
    }

    #[test]
    fn fits_both_kinds() {
        // 0, 203 and 1,000 nits in each, by the standards' own tables.
        for (kind, white, peak) in
            [(ffi::AVCOL_TRC_SMPTE2084, 0.5807, 0.7518), (ffi::AVCOL_TRC_ARIB_STD_B67, 0.75, 1.)]
        {
            assert_eq!(shown(kind, [0.; 3]), [0, 0, 0, 255]);
            let paper = shown(kind, [white; 3]);
            assert!(paper[..3].iter().all(|it| (188..194).contains(it)), "{paper:?}");
            let brightest = shown(kind, [peak; 3]);
            assert!(brightest[..3].iter().all(|it| *it > 252), "{brightest:?}");
            // BT.2020's red is more than ordinary screens have.
            let red = shown(kind, [white, 0., 0.]);
            assert!(red[2] > 190 && red[1] == 0 && red[0] == 0, "{red:?}");
        }
        assert!(Bright::new(ffi::AVCOL_TRC_BT709).is_none());
    }
}
