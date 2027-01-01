import { describe, it, expect } from 'vitest';
import { createRequire } from 'module';

const require = createRequire(import.meta.url);
const { createScreenShare, CHOICE_MS } = require('../screenShare.js');

const ORIGIN = 'voicaw://app';

function image(data) {
    return { isEmpty: () => data == null, toDataURL: () => `data:image/png;base64,${data}` };
}

const SOURCES = [
    { id: 'screen:0:0', name: 'Entire screen', thumbnail: image('s0'), appIcon: null },
    { id: 'window:11:0', name: 'Voicaw', thumbnail: image('own'), appIcon: image('i') },
    { id: 'window:12:0', name: 'Notes', thumbnail: image('w12'), appIcon: image('n') },
];

function setUp({ platform = 'win32', clock = { t: 1000 }, deviceSound, processSound } = {}) {
    const asked = [];
    const desktopCapturer = {
        getSources: async (options) => {
            asked.push(options);
            return SOURCES;
        },
    };
    const share = createScreenShare({
        desktopCapturer, platform, origin: ORIGIN, ownSourceId: () => 'window:11:0', now: () => clock.t, deviceSound, processSound,
    });
    return { share, asked, clock };
}

const request = (changes = {}) => ({
    securityOrigin: `${ORIGIN}/`, frame: { url: `${ORIGIN}/guild/1/2` }, videoRequested: true, audioRequested: true, ...changes,
});

function answer(share, req) {
    let streams;
    share.handleRequest(req, (s) => { streams = s; });
    return streams;
}

describe('screen sharing (screenShare.js)', () => {
    it('lists screens and windows with thumbnails, leaving out our own window', async () => {
        const { share, asked } = setUp();
        const { sources, canShareSound } = await share.listSources();
        expect(asked[0].types).toEqual(['screen', 'window']);
        expect(canShareSound).toBe(true);
        expect(sources).toEqual([
            { id: 'screen:0:0', name: 'Entire screen', kind: 'screen', thumbnail: 'data:image/png;base64,s0', icon: null },
            { id: 'window:12:0', name: 'Notes', kind: 'window', thumbnail: 'data:image/png;base64,w12', icon: 'data:image/png;base64,n' },
        ]);
    });

    it('lists running games among the windows, with their window\'s source (game capture)', async () => {
        const desktopCapturer = { getSources: async () => SOURCES };
        const share = createScreenShare({
            desktopCapturer, platform: 'win32', origin: ORIGIN, ownSourceId: () => 'window:11:0',
            listGames: async () => [
                { hwnd: '12', pid: 7, title: 'Notes the game', width: 800, height: 600 },
                { hwnd: '99', pid: 8, title: 'Not a listed window', width: 800, height: 600 },
                { hwnd: '11', pid: 9, title: 'Our own window', width: 800, height: 600 },
            ],
        });
        const { games, sources } = await share.listSources();
        expect(games).toEqual([
            { hwnd: '12', name: 'Notes the game', sourceId: 'window:12:0', thumbnail: 'data:image/png;base64,w12', icon: 'data:image/png;base64,n' },
        ]);
        expect(sources).toHaveLength(2);
        // A failing game list still lists the screens and windows.
        const failing = createScreenShare({ desktopCapturer, platform: 'win32', origin: ORIGIN, listGames: async () => { throw new Error('no helper'); } });
        expect((await failing.listSources()).games).toEqual([]);
        expect((await setUp().share.listSources()).games).toEqual([]);
    });

    it('answers the next request with the source picked, and system sound on Windows', async () => {
        const { share } = setUp();
        await share.listSources();
        expect(share.choose('window:12:0', true)).toBe(true);
        expect(answer(share, request())).toEqual({ video: { id: 'window:12:0', name: 'Notes' }, audio: 'loopback' });
        // Only once.
        expect(answer(share, request())).toEqual({});
    });

    it('shares no sound unless asked for, or where the system has none to give', async () => {
        const windows = setUp();
        await windows.share.listSources();
        windows.share.choose('screen:0:0', false);
        expect(answer(windows.share, request())).toEqual({ video: { id: 'screen:0:0', name: 'Entire screen' } });
        windows.share.choose('screen:0:0', true);
        expect(answer(windows.share, request({ audioRequested: false })).audio).toBeUndefined();

        const mac = setUp({ platform: 'darwin' });
        expect((await mac.share.listSources()).canShareSound).toBe(false);
        mac.share.choose('screen:0:0', true);
        expect(answer(mac.share, request())).toEqual({ video: { id: 'screen:0:0', name: 'Entire screen' } });
    });

    it('on Linux, offers sound when the app can make it (streamSound.js), never as loopback', async () => {
        const linux = setUp({ platform: 'linux', deviceSound: async () => true });
        expect(await linux.share.listSources()).toMatchObject({ canShareSound: true, soundFrom: 'device' });
        linux.share.choose('screen:0:0', true);
        expect(answer(linux.share, request())).toEqual({ video: { id: 'screen:0:0', name: 'Entire screen' } });

        const plainPulse = setUp({ platform: 'linux', deviceSound: async () => false });
        expect(await plainPulse.share.listSources()).toMatchObject({ canShareSound: false, soundFrom: null });
        expect(await setUp().share.listSources()).toMatchObject({ soundFrom: 'system' });
    });

    it('on Windows with our helper, records the sound itself: a window\'s program, or a screen without the app', async () => {
        const { share } = setUp({ processSound: () => true });
        expect(await share.listSources()).toMatchObject({ canShareSound: true, soundFrom: 'process' });
        share.choose('window:12:0', true);
        expect(share.soundTarget()).toEqual({ kind: 'window', hwnd: '12' });
        // getDisplayMedia gets no sound: Chromium's loopback carried the call's voices.
        expect(answer(share, request())).toEqual({ video: { id: 'window:12:0', name: 'Notes' } });
        share.choose('screen:0:0', true);
        expect(share.soundTarget()).toEqual({ kind: 'screen' });
        share.choose('screen:0:0', false);
        expect(share.soundTarget()).toBeNull();
        share.choose('window:99:0', true);
        expect(share.soundTarget()).toBeNull();
    });

    it('refuses without a pick, a pick it never listed, our own window, or a stale pick', async () => {
        const { share, clock } = setUp();
        expect(answer(share, request())).toEqual({});
        await share.listSources();
        expect(share.choose('window:99:0', false)).toBe(false);
        expect(answer(share, request())).toEqual({});
        expect(share.choose('window:11:0', false)).toBe(false);
        share.choose('screen:0:0', false);
        clock.t += CHOICE_MS + 1;
        expect(answer(share, request())).toEqual({});
    });

    it('refuses other pages', async () => {
        const { share } = setUp();
        await share.listSources();
        share.choose('screen:0:0', false);
        expect(answer(share, request({ securityOrigin: 'https://evil.example', frame: { url: 'https://evil.example/' } }))).toEqual({});
        share.choose('screen:0:0', false);
        // A frame of another site inside ours.
        expect(answer(share, request({ frame: { url: 'https://evil.example/' } }))).toEqual({});
    });
});

describe('screen sharing where the system asks (Wayland)', () => {
    const PICKED = { id: 'window:1:0', name: '' };

    // `getSources` stands in for the system's picker.
    function setUpWayland(getSources = async () => [PICKED]) {
        const asked = [];
        const share = createScreenShare({
            desktopCapturer: { getSources: (options) => { asked.push(options); return getSources(); } },
            platform: 'linux', origin: ORIGIN, deviceSound: async () => true, systemPicker: true,
        });
        // Every answer given, so answering twice shows.
        const ask = async (req = request()) => {
            const answers = [];
            share.handleRequest(req, (streams) => answers.push(streams));
            await new Promise((resolve) => { setTimeout(resolve, 0); });
            return answers;
        };
        return { share, asked, ask };
    }

    it('opens the system\'s picker once per share, for screens and windows together', async () => {
        const { asked, ask } = setUpWayland();
        expect(await ask()).toEqual([{ video: PICKED }]);
        expect(asked).toEqual([{ types: ['screen', 'window'], thumbnailSize: { width: 0, height: 0 } }]);
        // The next share asks again.
        expect(await ask()).toEqual([{ video: PICKED }]);
        expect(asked).toHaveLength(2);
    });

    it('never opens it for the sound, or to list sources', async () => {
        const { share, asked } = setUpWayland();
        expect(await share.soundOptions()).toEqual({ canShareSound: true, soundFrom: 'device' });
        expect(await share.listSources()).toEqual({ canShareSound: true, soundFrom: 'device', sources: [], games: [] });
        expect(asked).toHaveLength(0);
    });

    it('ends the request once when cancelled, without asking again', async () => {
        let cancel = true;
        const { asked, ask } = setUpWayland(async () => {
            if (cancel) throw 'Failed to get sources.'; // as Electron rejects: a string
            return [PICKED];
        });
        expect(await ask()).toEqual([null]);
        expect(asked).toHaveLength(1);
        // And the next share still works.
        cancel = false;
        expect(await ask()).toEqual([{ video: PICKED }]);
    });

    it('shares nothing unless exactly one source was picked', async () => {
        expect(await setUpWayland(async () => []).ask()).toEqual([null]);
        // A plain list of everything: nobody was asked.
        expect(await setUpWayland(async () => SOURCES).ask()).toEqual([null]);
    });

    it('refuses a second request while the picker is open', async () => {
        let pick;
        const { asked, ask } = setUpWayland(() => new Promise((resolve) => { pick = resolve; }));
        const first = await ask();
        expect(first).toEqual([]);
        expect(await ask()).toEqual([null]);
        expect(asked).toHaveLength(1);
        pick([PICKED]);
        await new Promise((resolve) => { setTimeout(resolve, 0); });
        expect(first).toEqual([{ video: PICKED }]);
    });

    it('refuses other pages, and requests without video, without asking', async () => {
        const { asked, ask } = setUpWayland();
        expect(await ask(request({ securityOrigin: 'https://evil.example', frame: { url: 'https://evil.example/' } }))).toEqual([null]);
        expect(await ask(request({ frame: { url: 'https://evil.example/' } }))).toEqual([null]);
        expect(await ask(request({ videoRequested: false }))).toEqual([null]);
        expect(asked).toHaveLength(0);
    });
});
