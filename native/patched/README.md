# Crates we had to change

Copies of others' crates (each with its own licence inside), used through `../Cargo.toml` (`[patch.crates-io]`,
or as a dependency by path). Every change has a comment starting with `Voicaw:`. When GPUI is
updated: drop a copy whose changes are in the new version, or copy the new version and make them again.

| Crate | Change | Why |
|---|---|---|
| `gpui_platform_linux` 0.3.0 | `x11/client.rs`: nothing is asked of the input method before its first answer (`enable_ime`, `update_ime_position`, `reset_ime`) | If the window got focus or a key first (about one start in four), the input method was dropped until the app was restarted: zed-industries/gpui#124, zed-industries/zed#59662. Checked by `compare/ime.mjs`. |
| the same | `x11/window.rs`: a window says where it's to be, twice. `x11/client.rs`, `wayland/client.rs`: the graphics driver is let go with the last window | A window opened again from the tray was put somewhere else, and an app without a window kept some 15 MB more here, and the driver's own on a real card. Checked by `compare/desktop.py`. |
| `deep_filter` (DeepFilterNet `d375b2d8`, the commit of today's WebAssembly) | Only what runs the model, with `tract` 0.22 instead of 0.21, and the model itself (`model/`) | What's on crates.io is from 2022 and can't run DeepFilterNet 3. Its sound is compared with today's in `sound/tests/noise.rs`. |
| `pulseaudio` 0.3.2 | Its own project's fixes that aren't released yet (its pull requests 17, 23 and 24: microphones and speakers still starting on PipeWire, a megabyte cleared at every wake, finding the socket as PulseAudio's own library does). `client/reactor.rs`: a stream the server ends is dropped, and a microphone that's moved to what the speakers play is ended | Without them: no list of devices at times, 5% of a processor for nothing, and a call that hears itself when the microphone's unplugged. Checked by `compare/sound.py`. |
