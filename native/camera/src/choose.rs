//! Which of the ways a camera can film is the best for a call.

/// What a call sends (`cameraOptions` in `client/src/voice/videoSettings.js`).
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const PER_SECOND: f64 = 30.;

/// `T`: the system's own name for how it's sent to us.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mode<T> {
    pub size: (u32, u32),
    pub per_second: f64,
    pub what: T,
}

/// The nearest to what a call sends, as browsers choose; of those that are as near, the one that comes first in
/// `easiest`. One that isn't in there can't be used.
pub(crate) fn best<T: Copy + PartialEq>(
    modes: impl IntoIterator<Item = Mode<T>>,
    easiest: &[T],
) -> Option<Mode<T>> {
    let usable = modes.into_iter().filter_map(|mode| {
        let ease = easiest.iter().position(|one| *one == mode.what)?;
        let far = |is: f64, wanted: f64| (is - wanted).abs() / is.max(wanted);
        // More of them than are needed are left out again.
        let rate = far(mode.per_second.min(PER_SECOND), PER_SECOND);
        let (width, height) = mode.size;
        let size = far(width.into(), WIDTH.into()) + far(height.into(), HEIGHT.into());
        // 29.97 is 30.
        Some((mode, ((size + rate) * 100.).round(), ease))
    });
    let nearest = usable.min_by(|one, other| one.1.total_cmp(&other.1).then(one.2.cmp(&other.2)));
    nearest.map(|(mode, ..)| mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(modes: &[(u32, u32, f64, char)]) -> Option<(u32, u32, f64, char)> {
        let modes = modes.iter().map(|&(width, height, per_second, what)| Mode {
            size: (width, height),
            per_second,
            what,
        });
        best(modes, &['n', 'y', 'j']).map(|it| (it.size.0, it.size.1, it.per_second, it.what))
    }

    #[test]
    fn the_nearest_is_taken() {
        // As most of them are: large ones only come fast as JPEGs.
        let usual = [
            (640, 480, 30., 'y'),
            (1280, 720, 10., 'y'),
            (640, 480, 30., 'j'),
            (1280, 720, 29.97, 'j'),
            (1280, 720, 30., 'j'),
            (1920, 1080, 30., 'j'),
        ];
        assert_eq!(chosen(&usual), Some((1280, 720, 29.97, 'j')));
        // Either's fast enough.
        let both = [(1280, 720, 60., 'j'), (1280, 720, 30., 'y')];
        assert_eq!(chosen(&both), Some((1280, 720, 30., 'y')));
        assert_eq!(chosen(&[(640, 480, 30., 'y'), (1920, 1080, 30., 'y')]).unwrap().0, 1920);
        assert_eq!(chosen(&[(640, 480, 30., 'y'), (320, 240, 30., 'n')]).unwrap().0, 640);
    }

    #[test]
    fn one_we_cannot_read_is_not() {
        assert_eq!(chosen(&[(1280, 720, 30., 'h'), (320, 240, 15., 'y')]).unwrap().3, 'y');
        assert_eq!(chosen(&[(1280, 720, 30., 'h')]), None);
    }
}
