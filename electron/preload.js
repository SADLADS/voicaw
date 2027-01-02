// The page's window onto the desktop app: `window.voicawDesktop` (client/src/utils/desktop.js
// wraps it). Only these calls, never Node or ipcRenderer itself.
const { contextBridge, ipcRenderer, sharedTexture, webFrame } = require('electron');

// systemPicker.js's SYSTEM_PICKER_ARG (a sandboxed preload can't require our files).
const systemPicker = process.argv.includes('--voicaw-system-picker');
// shortcuts.js's SHORTCUTS_NEED_BINDING_ARG.
const shortcutsNeedBinding = process.argv.includes('--voicaw-shortcuts-need-binding');

function listen(channel) {
    return (callback) => {
        const listener = (_event, value) => callback(value);
        ipcRenderer.on(channel, listener);
        return () => ipcRenderer.removeListener(channel, listener);
    };
}

contextBridge.exposeInMainWorld('voicawDesktop', {
    platform: process.platform,
    getInfo: () => ipcRenderer.invoke('desktop:info'),
    // How long the computer has been without input: { seconds, locked }, or null (idle.js).
    getIdle: () => ipcRenderer.invoke('desktop:idle'),
    // The saved login, kept in the app's own file (loginStore.js) by the main process, which adds
    // it to the API's requests itself (apiLogin.js): get() is { known, login } (who and which
    // session, never the token); set(null) logs out, set(token) takes over a token an older
    // version kept in localStorage. Synchronous, so it's on disk before the page goes on.
    login: {
        get: () => ipcRenderer.sendSync('desktop:login-get'),
        set: (token) => ipcRenderer.sendSync('desktop:login-set', token),
    },
    notify: (notification) => ipcRenderer.send('desktop:notify', notification),
    // Takes down the notification tagged `tag` (its chat was read).
    closeNotification: (tag) => ipcRenderer.send('desktop:close-notification', tag),
    // Linux with no notification service answering (electron/notificationService.js): the page
    // shows these itself ({ title, body, url, icon, tag }), and takes down the one tagged `tag`.
    onInAppNotification: listen('desktop:in-app-notification'),
    onInAppNotificationClose: listen('desktop:in-app-notification-close'),
    setUnread: (unread) => ipcRenderer.send('desktop:unread', unread),
    getSettings: () => ipcRenderer.invoke('desktop:settings'),
    // Hyprland: global shortcuts do nothing until their keys are bound in its config too.
    shortcutsNeedBinding,
    // Resolves to { settings, failedShortcuts }.
    updateSettings: (changes) => ipcRenderer.invoke('desktop:update-settings', changes),
    // 'available' | 'downloading' | 'current' | 'unsupported' | 'error'
    checkForUpdates: () => ipcRenderer.invoke('desktop:check-updates'),
    // Looks once more for a newer version, downloads it if there is one, then restarts onto
    // it; resolves to false if there was nothing to install.
    installUpdate: () => ipcRenderer.invoke('desktop:install-update'),
    // Screen sharing: { canShareSound, soundFrom, sources: [{ id, name, kind, thumbnail, icon }] }; then
    // chooseScreenSource(id, audio) before getDisplayMedia (electron/screenShare.js).
    getScreenSources: () => ipcRenderer.invoke('desktop:screen-sources'),
    chooseScreenSource: (id, audio) => ipcRenderer.invoke('desktop:choose-screen-source', id, audio),
    // On Wayland (`systemPicker`) the system asks what to share, so neither is used: only
    // getScreenSound(), { canShareSound, soundFrom }, then getDisplayMedia.
    systemPicker,
    getScreenSound: () => ipcRenderer.invoke('desktop:screen-sound'),
    // Linux (soundFrom 'device'): makes the microphone carrying the other programs' sound,
    // resolving to { label } (to find it among the devices) or null; stop when the share ends.
    startStreamSound: () => ipcRenderer.invoke('desktop:stream-sound-start'),
    stopStreamSound: () => ipcRenderer.invoke('desktop:stream-sound-stop'),
    // Windows (soundFrom 'process', electron/processSound.js): the sound of the source just
    // picked, without the app's own. start() resolves to { id, sampleRate, channels } or
    // { error: { code, message } }; onData({ id, data }) gets its PCM (16-bit stereo
    // Uint8Array; null once it ended by itself); stop when the share ends.
    processSound: process.platform === 'win32' ? {
        start: () => ipcRenderer.invoke('desktop:process-sound-start'),
        stop: () => ipcRenderer.invoke('desktop:process-sound-stop'),
        onData: listen('desktop:process-sound'),
    } : null,
    // Game capture (Windows, electron/gameCapture.js): getScreenSources' `games` (the window
    // handle `hwnd`), start(hwnd, fps) resolving to { id, width, height } or { error: { code,
    // message } }, onState({ id, state: 'live' | 'error' | 'stopped', ... }), and onFrame(callback):
    // callback(imported) for every frame, which calls imported.getVideoFrame() (and closes that
    // frame when done with it); the texture is let go here once the callback returns.
    gameCapture: process.platform === 'win32' && sharedTexture ? {
        start: (hwnd, fps) => ipcRenderer.invoke('desktop:game-capture-start', String(hwnd), Number(fps)),
        stop: () => ipcRenderer.invoke('desktop:game-capture-stop'),
        setFrameRate: (fps) => ipcRenderer.send('desktop:game-capture-fps', Number(fps)),
        onState: listen('desktop:game-capture'),
        onFrame: (callback) => {
            sharedTexture.setSharedTextureReceiver(async ({ importedSharedTexture }) => {
                try {
                    await callback(importedSharedTexture);
                } finally {
                    importedSharedTexture.release();
                }
            });
            // Frames still arriving after that are let go unseen.
            return () => sharedTexture.setSharedTextureReceiver(async ({ importedSharedTexture }) => importedSharedTexture.release());
        },
    } : null,
    // The page's right-click menu: Electron's own paste, and its checker for what the page
    // has no dictionary for (electron/spellcheck.js), kept to the account's words.
    paste: () => ipcRenderer.send('desktop:paste'),
    spelling: {
        isMisspelled: (word) => webFrame.isWordMisspelled(String(word)),
        suggestions: (word) => webFrame.getWordSuggestions(String(word)),
    },
    setSpellingWords: (words) => ipcRenderer.send('desktop:spelling-words', words),
    // A linked page for a link preview in an encrypted chat (electron/pageFetch.js):
    // { status, url, contentType, html } or null.
    fetchPage: (url) => ipcRenderer.invoke('desktop:fetch-page', String(url)),
    // Saving a file a piece at a time (electron/fileSave.js): start(name) asks where (resolves
    // to an id, or null if cancelled), then append(id, Uint8Array) each piece, then finish(id),
    // or cancel(id) to delete what was written.
    saveFile: {
        start: (name) => ipcRenderer.invoke('desktop:save-start', String(name)),
        append: (id, bytes) => ipcRenderer.invoke('desktop:save-append', id, bytes),
        finish: (id) => ipcRenderer.invoke('desktop:save-finish', id),
        cancel: (id) => ipcRenderer.invoke('desktop:save-cancel', id),
    },
    // Files the app saved, for the download popup (electron/downloads.js): onDownload({ id,
    // name, folder }) as each one finishes; open(id) resolves to '' or why it couldn't.
    downloads: {
        open: (id) => ipcRenderer.invoke('desktop:download-open', id),
        showInFolder: (id) => ipcRenderer.invoke('desktop:download-show', id),
        remove: (id) => ipcRenderer.invoke('desktop:download-delete', id),
    },
    // Rich Presence: what the games on this computer say you're doing (electron/gameActivities.js),
    // now and whenever it changes.
    getActivities: () => ipcRenderer.invoke('desktop:activities'),
    // The in-game overlay (electron/overlay.js): what it shows of the voice channel or call
    // you're in (client utils/overlay.js), or null when you're not.
    setOverlayVoice: (state) => ipcRenderer.send('desktop:overlay-voice', state),
    // Push to talk while another app has focus (electron/pushToTalk.js): listens for `key`
    // (client voice/pushToTalkKeys.js; null stops), resolving whether it can; then
    // onPushToTalk(down) as it goes down and up.
    setPushToTalk: (key) => ipcRenderer.invoke('desktop:push-to-talk', key),
    // The page's own title bar (client components/DesktopTitleBar.jsx): the window's
    // { maximized, fullScreen, focused }, now and whenever it changes, and its buttons
    // ('minimize', 'maximize' (or back again), 'close': as the window's own close, so to the
    // tray if that's on).
    getWindowState: () => ipcRenderer.invoke('desktop:window-state'),
    windowAction: (action) => ipcRenderer.send('desktop:window', action),
    onWindowState: listen('desktop:window-state'),
    onActivities: listen('desktop:activities'),
    onDownload: listen('desktop:download-done'),
    onNavigate: listen('desktop:navigate'),
    onShortcut: listen('desktop:shortcut'),
    onPushToTalk: listen('desktop:push-to-talk'),
    onUpdateReady: listen('desktop:update-ready'),
    onUpdateProgress: listen('desktop:update-progress'), // 0 to 1, while downloading
});
