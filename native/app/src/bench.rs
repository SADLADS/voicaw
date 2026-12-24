//! Moments that `bench.py` times, written to standard output when `VOICAW_BENCH` is set.

use std::io::Write;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static ON: LazyLock<bool> = LazyLock::new(|| std::env::var_os("VOICAW_BENCH").is_some());

pub fn mark(moment: &str) {
    if *ON {
        // Nobody reading it any more is no reason to stop.
        let _ = writeln!(std::io::stdout(), "bench {moment}");
    }
}

/// Which picture of a video is on screen now, and what time it is, in thousandths of a second.
pub fn picture(at: Duration) {
    if *ON {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        mark(&format!("picture {} {}", at.as_millis(), now.as_millis()));
    }
}
