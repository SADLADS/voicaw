# Crates we had to change

Copies of published crates (each with its own licence inside), used instead of crates.io's through
`[patch.crates-io]` in `../Cargo.toml`. Every change has a comment starting with `Voicaw:`. When GPUI is
updated: drop a copy whose changes are in the new version, or copy the new version and make them again.

| Crate | Change | Why |
|---|---|---|
| `gpui_platform_linux` 0.3.0 | `x11/client.rs`: nothing is asked of the input method before its first answer (`enable_ime`, `update_ime_position`, `reset_ime`) | If the window got focus or a key first (about one start in four), the input method was dropped until the app was restarted: zed-industries/gpui#124, zed-industries/zed#59662. Checked by `compare/ime.mjs`. |
