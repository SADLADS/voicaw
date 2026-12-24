//! LiveKit's library, GPUI and FFmpeg get along in one program: they're linked together, and each still works.
#![allow(clippy::unwrap_used)]

use voicaw_call::Call;

#[test]
fn a_call_beside_the_window() {
    // Never opened: a test has no screen for certain. But all of GPUI's platform is linked with it.
    let window: fn() -> _ = gpui_platform::application;
    std::hint::black_box(window);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    // Nobody's there.
    let joined = runtime.block_on(Call::join("ws://127.0.0.1:1", "", Some(&[1; 32])));
    assert!(joined.is_err());
}
