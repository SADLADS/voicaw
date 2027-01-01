// Screen sharing in the desktop app. A browser shows its own picker for getDisplayMedia;
// Electron has none, so the page shows ours (ScreenPicker in the client): it asks for the
// screens and windows (`listSources`, with thumbnails), the person picks one, the page says
// which (`choose`), then calls getDisplayMedia as usual, and `handleRequest` (the session's
// display media handler) answers it with that source. A choice is good for one request, for
// a minute, and only for a source we listed.
//
// On Wayland (`systemPicker`, systemPicker.js) the system asks instead: every getSources() opens
// its picker and returns only what was picked. So nothing is listed or chosen there, and
// `handleRequest` calls getSources() itself, once per share.
//
// Sound, never with this app's own (the call's voices), like Discord. Windows: our helper
// records it with Windows' per-process loopback (processSound.js; `soundFrom: 'process'`): a
// window's program only, or for a screen everything but this app; `soundTarget()` says which,
// for the pick just made. Chromium's own system sound ("loopback", asked with restrictOwnAudio)
// still carried the call's voices on Windows 11, so it's only used where the helper can't be
// (`soundFrom: 'system'`: before Windows 10 2004, or a development run without it). On Linux
// with PipeWire the page records a virtual microphone of ours (streamSound.js; 'device').

const CHOICE_MS = 60 * 1000;
const THUMBNAIL = { width: 384, height: 216 };

const canShareSound = (platform) => platform === 'win32';

// Game capture (gameCapture.js, Windows): `listGames()` resolves to the games' windows; each one
// that's also among the windows listed here comes back in `games` too, with its window's source
// (the page starts sharing that window, for its sound and as the fallback, then swaps in the
// game's own frames).
const windowHandle = (id) => /^window:(\d+):/.exec(id)?.[1] ?? null;

// `deviceSound()`: whether streamSound.js can make the sound here (resolves to a boolean);
// `processSound()`: whether processSound.js can (a boolean).
function createScreenShare({ desktopCapturer, platform, origin, ownSourceId = () => null, deviceSound = async () => false, processSound = () => false, listGames = async () => [], systemPicker = false, now = Date.now }) {
    let listed = new Map(); // id → source, from the last listing
    let choice = null; // { source, audio, at }
    let asking = false; // the system's picker is open (systemPicker)
    let target = null; // the last pick's sound for processSound.js: { kind: 'window', hwnd } | { kind: 'screen' }

    // Whether a share can have sound, and how the page gets it: from getDisplayMedia, or from
    // streamSound.js's microphone.
    async function soundOptions() {
        const loopback = canShareSound(platform);
        const device = !loopback && await deviceSound().catch(() => false);
        return {
            canShareSound: loopback || device,
            soundFrom: loopback ? (processSound() ? 'process' : 'system') : device ? 'device' : null,
        };
    }

    // Screens first, then windows (not our own), each { id, name, kind, thumbnail, icon }; and
    // `games`, { hwnd, name, sourceId, thumbnail, icon } (see above).
    async function listSources() {
        if (systemPicker) return { ...await soundOptions(), sources: [], games: [] };
        const [sources, gameWindows] = await Promise.all([
            desktopCapturer.getSources({
                types: ['screen', 'window'],
                thumbnailSize: THUMBNAIL,
                fetchWindowIcons: true,
            }),
            listGames().catch(() => []),
        ]);
        const own = ownSourceId();
        const kept = sources.filter((source) => source.id !== own);
        listed = new Map(kept.map((source) => [source.id, source]));
        const sound = await soundOptions();
        const shown = kept.map((source) => ({
            id: source.id,
            name: source.name,
            kind: source.id.startsWith('screen:') ? 'screen' : 'window',
            thumbnail: source.thumbnail?.isEmpty?.() ? null : source.thumbnail?.toDataURL() ?? null,
            icon: source.appIcon && !source.appIcon.isEmpty() ? source.appIcon.toDataURL() : null,
        }));
        const games = gameWindows.flatMap((game) => {
            const source = shown.find((s) => s.kind === 'window' && windowHandle(s.id) === game.hwnd);
            return source ? [{ hwnd: game.hwnd, name: game.title || source.name, sourceId: source.id, thumbnail: source.thumbnail, icon: source.icon }] : [];
        });
        return {
            ...sound,
            sources: shown,
            games,
        };
    }

    // The page's pick, for its next getDisplayMedia. False if it wasn't one we listed.
    function choose(id, audio) {
        const source = listed.get(id);
        target = null;
        if (!source) {
            choice = null;
            return false;
        }
        const sound = audio === true && canShareSound(platform);
        const ours = sound && processSound();
        if (ours) target = source.id.startsWith('window:') ? { kind: 'window', hwnd: windowHandle(source.id) } : { kind: 'screen' };
        // With our own sound, getDisplayMedia gets none.
        choice = { source, audio: sound && !ours, at: now() };
        return true;
    }

    // Where the last pick's sound comes from, for processSound.js (or null: none of ours).
    const soundTarget = () => target;

    // The system's picker, opened once: what was picked, or null (cancelled, which rejects).
    // Screens and windows asked for together, or each would open a picker of its own; no
    // thumbnail, which would wait for the first frame. Anything but one source means nobody
    // was asked, so it's never shared.
    async function askSystem() {
        asking = true;
        try {
            const sources = await desktopCapturer.getSources({ types: ['screen', 'window'], thumbnailSize: { width: 0, height: 0 } });
            return sources.length === 1 ? sources[0] : null;
        } catch {
            return null;
        } finally {
            asking = false;
        }
    }

    // setDisplayMediaRequestHandler's handler.
    function handleRequest(request, callback) {
        const picked = choice;
        choice = null;
        // Electron gives the origin as "voicaw://app/".
        const ours = request.securityOrigin?.replace(/\/$/, '') === origin && (request.frame?.url ?? `${origin}/`).startsWith(`${origin}/`);
        if (systemPicker) {
            // null refuses as {} does, without Electron throwing (here it'd be in a promise).
            // The sound is never part of it: the page records streamSound.js's microphone.
            if (!ours || !request.videoRequested || asking) callback(null);
            else askSystem().then((source) => callback(source && { video: { id: source.id, name: source.name } }));
            return;
        }
        if (!ours || !picked || now() - picked.at > CHOICE_MS || !request.videoRequested) {
            callback({});
            return;
        }
        const streams = { video: { id: picked.source.id, name: picked.source.name } };
        if (picked.audio && request.audioRequested) streams.audio = 'loopback';
        callback(streams);
    }

    return { listSources, soundOptions, choose, handleRequest, soundTarget };
}

module.exports = { createScreenShare, canShareSound, CHOICE_MS };
