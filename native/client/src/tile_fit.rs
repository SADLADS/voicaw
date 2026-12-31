//! How large cameras can be beside each other (`tileFit.js`).

/// Between two of them.
pub const GAP: f32 = 12.;
/// They're never smaller, unless there isn't even room for one.
pub const LEAST: f32 = 160.;

/// How wide each of `count` cameras can be so that all of them are seen. With too many for that they're as small as they may
/// be, and there's something to scroll.
pub fn tile_width(width: f32, height: f32, count: u16) -> f32 {
    if width <= 0. || height <= 0. {
        return LEAST;
    }
    let widths = (1..=count).map(|columns| {
        let rows = count.div_ceil(columns);
        let (columns, rows) = (f32::from(columns), f32::from(rows));
        let by_width = (width - GAP * (columns - 1.)) / columns;
        let by_height = (height - GAP * (rows - 1.)) / rows * 16. / 9.;
        by_width.min(by_height)
    });
    widths.fold(LEAST, f32::max).min(width).floor()
}

#[cfg(test)]
mod tests {
    use super::tile_width;

    #[test]
    fn as_wide_as_there_is_room_for() {
        // One is as large as it gets.
        assert_eq!(tile_width(1200., 900., 1), 1200.);
        assert_eq!(tile_width(1600., 450., 1), 800.);
        // Two are beside each other, or above each other.
        assert_eq!(tile_width(1412., 700., 2), 700.);
        assert_eq!(tile_width(358., 600., 2), 358.);
        // Never too small, nor wider than there's room.
        assert_eq!(tile_width(800., 200., 30), 160.);
        assert_eq!(tile_width(120., 200., 30), 120.);
        // There's no room yet.
        assert_eq!(tile_width(0., 0., 2), 160.);
    }
}
