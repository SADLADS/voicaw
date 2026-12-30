//! When a voice channel that's lost is joined again, as `client/src/voice/rejoin.js` has it. LiveKit tries by itself, but
//! may take minutes to give up, and can't get in with a token that's no longer valid.

use std::time::Duration;

/// How long it's tried.
pub const FOR: Duration = Duration::from_secs(5 * 60);
/// How long LiveKit may try by itself.
pub const TAKE_OVER_AFTER: Duration = Duration::from_secs(15);

/// What to wait before trying for the `tries`th time (0 first).
pub fn delay(tries: usize) -> Duration {
    const SECONDS: [u64; 5] = [0, 1, 2, 5, 10];
    Duration::from_secs(SECONDS[tries.min(SECONDS.len() - 1)])
}

/// Whether the API's answer to asking for a token (none: it didn't answer) is a no, after which it isn't asked again.
pub fn is_refused(status: Option<u16>) -> bool {
    status.is_some_and(|it| it == 503 || (400..500).contains(&it) && it != 408 && it != 429)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_today() {
        let waits = [0, 1, 2, 3, 4, 5, 90].map(|tries| delay(tries).as_secs());
        assert_eq!(waits, [0, 1, 2, 5, 10, 10, 10]);
        for status in [400, 403, 404, 503] {
            assert!(is_refused(Some(status)), "{status}");
        }
        for status in [None, Some(408), Some(429), Some(500), Some(502)] {
            assert!(!is_refused(status), "{status:?}");
        }
    }
}
