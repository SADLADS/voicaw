// How long the computer has been without input anywhere, so your phone stays quiet while you're
// using it, whatever window you're in (server/phonePushes.js): { seconds, locked }, or null where
// Chromium can't tell. On Linux that's Wayland: it only sees input to X there, and would say the
// computer is always in use, or never (the page then goes by input in Voicaw).
function systemIdle(powerMonitor, { platform = process.platform, env = process.env } = {}) {
    if (platform === 'linux' && (env.XDG_SESSION_TYPE === 'wayland' || env.WAYLAND_DISPLAY)) return null;
    try {
        const seconds = powerMonitor.getSystemIdleTime();
        if (!Number.isFinite(seconds) || seconds < 0) return null;
        return { seconds, locked: powerMonitor.getSystemIdleState(60) === 'locked' };
    } catch {
        return null;
    }
}

module.exports = { systemIdle };
