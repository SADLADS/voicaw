//! Times in words that go on counting: "in 7 hours".

use std::time::Duration;

use gpui::{Context, Task};
use jiff::Timestamp;
use voicaw_client::dates::stays;

/// The longest it's slept: a computer that was asleep, or whose clock was put right, isn't wrong for longer.
const LONGEST: Duration = Duration::from_secs(60);

/// Now, in milliseconds since 1970.
pub fn now() -> i64 {
    Timestamp::now().as_millisecond()
}

/// Calls `change` once one of these reads differently than it does now, while the task's kept. Nothing runs until then.
pub fn when_changed<T: 'static>(
    seconds: impl IntoIterator<Item = i64>,
    cx: &mut Context<T>,
    change: impl FnOnce(&mut T, &mut Context<T>) + 'static,
) -> Option<Task<()>> {
    let now = now();
    let first = seconds.into_iter().map(|at| stays(at.saturating_mul(1000), now)).min()?;
    Some(cx.spawn(async move |this, cx| {
        cx.background_executor().timer(first.min(LONGEST)).await;
        // It may be gone.
        drop(this.update(cx, change));
    }))
}
