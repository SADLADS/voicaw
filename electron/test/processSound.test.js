import { describe, it, expect, vi } from 'vitest';
import { createRequire } from 'module';
import { EventEmitter, once } from 'events';
import { PassThrough } from 'stream';

const require = createRequire(import.meta.url);
const { createProcessSound, windowsBuild } = require('../processSound.js');

// A stand-in for voicaw-capture.exe --sound.
function fakeChild() {
    const child = new EventEmitter();
    child.stdin = new PassThrough();
    child.stdout = new PassThrough();
    child.stderr = new PassThrough();
    child.written = '';
    child.stdin.on('data', (data) => { child.written += String(data); });
    child.kill = vi.fn(() => child.emit('exit', null));
    child.say = (event) => child.stderr.write(`${JSON.stringify(event)}\n`);
    return child;
}

function setUp({ platform = 'win32', release = '10.0.22631', exists = true } = {}) {
    const children = [];
    const spawned = [];
    const sent = [];
    const sound = createProcessSound({
        platform,
        release,
        dir: 'C:\\app\\game-capture',
        fs: { existsSync: () => exists },
        spawn: (file, args) => {
            const child = fakeChild();
            children.push(child);
            spawned.push({ file, args });
            return child;
        },
        appPid: 4242,
        send: (id, data) => sent.push({ id, data: data && [...data] }),
    });
    return { sound, children, spawned, sent };
}

const tick = () => new Promise((resolve) => { setImmediate(resolve); });

describe('a screen share\'s sound on Windows (processSound.js)', () => {
    it('is only there on Windows 10 2004 and later, with the helper', () => {
        expect(windowsBuild('10.0.19045')).toBe(19045);
        expect(setUp().sound.available()).toBe(true);
        expect(setUp({ release: '10.0.19041' }).sound.available()).toBe(true);
        expect(setUp({ release: '10.0.18363' }).sound.available()).toBe(false);
        expect(setUp({ exists: false }).sound.available()).toBe(false);
        expect(setUp({ platform: 'linux', release: '6.12.0' }).sound.available()).toBe(false);
    });

    it('records a window\'s program, or a screen without the app, and passes on whole frames', async () => {
        const { sound, children, spawned, sent } = setUp();
        const started = sound.start({ kind: 'window', hwnd: '1234' });
        expect(spawned[0].args).toEqual(['--sound', 'window', '--hwnd', '1234']);
        expect(spawned[0].file).toMatch(/voicaw-capture\.exe$/);
        children[0].say({ event: 'started' });
        expect(await started).toEqual({ id: 1, sampleRate: 48000, channels: 2 });
        children[0].stdout.write(Buffer.from([1, 2, 3, 4, 5, 6]));
        await tick();
        children[0].stdout.write(Buffer.from([7, 8]));
        await tick();
        expect(sent).toEqual([{ id: 1, data: [1, 2, 3, 4] }, { id: 1, data: [5, 6, 7, 8] }]);

        const screen = sound.start({ kind: 'screen' });
        // Starting another stops the first.
        expect(children[0].written).toBe('stop\n');
        expect(spawned[1].args).toEqual(['--sound', 'screen', '--pid', '4242']);
        children[1].say({ event: 'started' });
        expect((await screen).id).toBe(2);
        children[0].stdout.write(Buffer.from([9, 9, 9, 9]));
        await tick();
        expect(sent).toHaveLength(2);
    });

    it('fails with the helper\'s code, or when nothing was picked', async () => {
        const { sound, children } = setUp();
        const started = sound.start({ kind: 'screen' });
        children[0].say({ event: 'error', code: 'unsupported', message: 'no' });
        await expect(started).rejects.toMatchObject({ code: 'unsupported' });
        await expect(sound.start(null)).rejects.toMatchObject({ code: 'bad_arguments' });
        await expect(sound.start({ kind: 'window', hwnd: '12; calc' })).rejects.toMatchObject({ code: 'bad_arguments' });
        await expect(setUp({ exists: false }).sound.start({ kind: 'screen' })).rejects.toMatchObject({ code: 'unsupported' });
    });

    it('says when it ended by itself, not when stopped', async () => {
        const { sound, children, sent } = setUp();
        const started = sound.start({ kind: 'screen' });
        children[0].say({ event: 'started' });
        await started;
        children[0].emit('exit', 0);
        expect(sent).toEqual([{ id: 1, data: null }]);

        const again = sound.start({ kind: 'screen' });
        children[1].say({ event: 'started' });
        await again;
        sound.stop();
        expect(children[1].written).toBe('stop\n');
        children[1].emit('exit', 0);
        expect(sent).toHaveLength(1);
        await once(children[1].stdin, 'finish');
    });
});
