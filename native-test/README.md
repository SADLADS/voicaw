# Native test app (throwaway)

Is a native Voicaw without Electron worth building? Not part of the app: no login, no network,
made-up messages. Toolkit: GPUI 0.3 with gpui-component; calls: LiveKit's Rust library.

## Results, 2026-12-24, on the server (Xvfb, no graphics card)

Same 300 messages (no pictures), window size and mouse wheel. The native window is a small part
of an app, so its memory would grow with the features; Electron's is the whole app.

| | Native test | Electron app today |
|---|---|---|
| Memory, chat open | 161 MB (about 56 of it software drawing) | 408 MB |
| Memory after scrolling | 162 MB | 508 MB |
| First frame | about 0.2 s (0.65 s the first time) | not measured the same way |
| Frames in 10 s of scrolling | 210 | 576 |
| Processor time for it | about 7 s | 5.8 s |

- Scrolling was worse natively here: GPUI redraws the whole window each frame, and with no
  graphics card the processor does it. It has to be measured on a real PC.
- 10,000 messages took about 10 MB more than 10. Pictures added about 90 MB while scrolling.
- Encrypted call with livekit-client 2.22 in Chrome: video both ways, screen sharing from Rust,
  nothing either way with a wrong key. Rust needs HKDF, not its default (PBKDF2).
- Not tested: sound, noise suppression, Windows screen sharing, Wayland, typing Japanese or Thai
  with an input method, screen readers. The .exe was only run on the user's PC (below).

## On the user's Windows PC, 2026-12-24

The .exe opens and runs. Scroll test: 1441 frames in 10 s, median 6.9 ms, slowest 1% 8.1 ms,
worst 11.3 ms: 144 a second, probably the monitor's limit. Today's app not measured there yet.

## Running

- `cargo run --release` (Linux needs libxkbcommon-x11-dev); `electron.mjs` measures today's app.
- `build-windows.sh`: the .exe (Windows 10 1903 or later), using an image made from `voicaw-mingw`
  plus gcc, g++, libc6-dev, cmake, make and nasm, tagged `voicaw-native-windows-build`.
  Shaders: `shaders/compile.c` under Wine with Electron's `d3dcompiler_47.dll`.
- `call/`: `docker build -t voicaw-native-call-build call`, `call/build.sh`, then `call.mjs`.
