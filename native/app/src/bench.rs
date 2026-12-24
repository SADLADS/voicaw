//! Moments that `bench.py` times, written to standard output when `VOICAW_BENCH` is set.

use std::{io::Write, sync::LazyLock};

static ON: LazyLock<bool> = LazyLock::new(|| std::env::var_os("VOICAW_BENCH").is_some());

pub fn mark(moment: &str) {
    if *ON {
        // Nobody reading it any more is no reason to stop.
        let _ = writeln!(std::io::stdout(), "bench {moment}");
    }
}
