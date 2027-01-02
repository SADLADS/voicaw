// Global keyboard shortcuts (they work while another app has focus): toggle mute, toggle
// deafen and unlocking the in-game overlay (overlay.js), set in Settings → Desktop App. Electron only reports key presses, never releases,
// so push to talk (held down) uses a keyboard hook instead (pushToTalk.js).

// On Wayland shortcuts go through xdg-desktop-portal, which sets up a session before it takes
// any. Releasing the last key while that's under way closes the session, and Electron then
// never asks for later ones (though register() still says true). So there, keys are never taken
// just to give them back, and changes add the new keys before releasing the old.
function usesShortcutPortal({ platform = process.platform, ozonePlatform }) {
    return platform === 'linux' && ozonePlatform === 'wayland';
}

// Hyprland's portal only lists an app's shortcuts (`hyprctl globalshortcuts`): the person has to
// bind the keys in its config. The page says so (preload.js's `shortcutsNeedBinding`).
function shortcutsNeedBinding({ platform = process.platform, env = process.env, ozonePlatform }) {
    return usesShortcutPortal({ platform, ozonePlatform })
        && String(env.XDG_CURRENT_DESKTOP ?? '').toLowerCase().split(':').includes('hyprland');
}

// How the preload script hears of it (webPreferences.additionalArguments).
const SHORTCUTS_NEED_BINDING_ARG = '--voicaw-shortcuts-need-binding';

// `apply(shortcuts, { checkOnly })` registers `shortcuts` ({ action: accelerator | null }),
// replacing whatever was registered. `onAction(action)` runs on a press. Actions in `checkOnly`
// aren't kept (a key only needed sometimes, which other apps can have the rest of the time):
// only taken and given back, to see whether they could be (not with the portal, which never
// says a key is in use). Returns the actions whose key couldn't be taken (in use by another
// app, or not a valid accelerator).
function createShortcuts({ globalShortcut, portal, onAction }) {
    const held = new Map(); // accelerator → action (only with the portal)

    function register(accelerator, callback) {
        try {
            return globalShortcut.register(accelerator, callback);
        } catch {
            return false;
        }
    }

    function applyToPortal(shortcuts, checkOnly) {
        const failed = [];
        const wanted = new Map();
        for (const [action, value] of Object.entries(shortcuts)) {
            if (!value || checkOnly.includes(action)) continue;
            // One spelling for each key, so the same key isn't taken twice.
            const accelerator = value.replace('CommandOrControl', 'Control');
            if (wanted.has(accelerator)) failed.push(action);
            else wanted.set(accelerator, action);
        }
        for (const [accelerator, action] of wanted) {
            if (held.has(accelerator) || register(accelerator, () => onAction(held.get(accelerator)))) held.set(accelerator, action);
            else failed.push(action);
        }
        for (const accelerator of [...held.keys()]) {
            if (wanted.has(accelerator)) continue;
            globalShortcut.unregister(accelerator);
            held.delete(accelerator);
        }
        return failed;
    }

    function apply(shortcuts, { checkOnly = [] } = {}) {
        if (portal) return applyToPortal(shortcuts, checkOnly);
        globalShortcut.unregisterAll();
        const failed = [];
        for (const [action, accelerator] of Object.entries(shortcuts)) {
            if (!accelerator) continue;
            const ok = register(accelerator, () => onAction(action));
            if (ok && checkOnly.includes(action)) globalShortcut.unregister(accelerator);
            if (!ok) failed.push(action);
        }
        return failed;
    }

    return { apply };
}

module.exports = { createShortcuts, usesShortcutPortal, shortcutsNeedBinding, SHORTCUTS_NEED_BINDING_ARG };
