// Whether the system asks what to share (Linux on Wayland, through xdg-desktop-portal) rather
// than our own picker. There every desktopCapturer.getSources() opens the system's picker and
// returns only what was picked, so the page must never list sources (screenShare.js).
//
// Both have to hold:
// - the app itself runs on Wayland: Chromium's own choice, which it writes to its command line
//   before main.js runs (so XWayland, `--ozone-platform=x11` and Gaming Mode are out);
// - Chromium's capturer will use the portal (WebRTC's IsRunningUnderWayland looks at these two
//   variables). Without the portal, getSources() lists everything and nobody is asked.
function usesSystemPicker({ platform = process.platform, env = process.env, ozonePlatform }) {
    return platform === 'linux'
        && ozonePlatform === 'wayland'
        && String(env.XDG_SESSION_TYPE ?? '').startsWith('wayland')
        && env.WAYLAND_DISPLAY !== undefined;
}

// How the preload script hears of it (webPreferences.additionalArguments).
const SYSTEM_PICKER_ARG = '--voicaw-system-picker';

module.exports = { usesSystemPicker, SYSTEM_PICKER_ARG };
