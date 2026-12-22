// A screen share's sound on Windows (see Screen sharing in docs/desktop-and-site.md). Chromium's
// own system sound ("loopback", even asked to leave the app out with restrictOwnAudio) still
// carried the call's voices to viewers (seen on Windows 11, 2026-12-16), so, like Discord and
// OBS, we record it ourselves with Windows' per-process loopback: game-capture's helper
// (voicaw-capture.exe --sound, helper/stream-sound.cpp) records only the shared window's program,
// or for a whole screen everything but this app's processes, and writes raw PCM on stdout,
// which goes to the page (`send`) to be published as the share's sound (client
// voice/processStreamSound.js). One at a time; it stops with the share, a reload or quitting.
//
// Windows 10 2004 (build 19041) and later have per-process loopback; older ones keep
// Chromium's loopback (`available()` false).

const path = require('path');
const readline = require('readline');

const HELPER = 'voicaw-capture.exe';
const MIN_BUILD = 19041;
const START_TIMEOUT_MS = 10 * 1000;
const SAMPLE_RATE = 48000;
const CHANNELS = 2;
const BYTES_PER_FRAME = CHANNELS * 2; // 16-bit

// os.release() on Windows: "10.0.<build>".
function windowsBuild(release) {
    const match = /^\d+\.\d+\.(\d+)/.exec(String(release ?? ''));
    return match ? Number(match[1]) : 0;
}

// `target`: { kind: 'window', hwnd } (only that window's program) or { kind: 'screen' } (all
// but the app, `appPid` and what it started). `send(id, Uint8Array)` gets the PCM (48 kHz,
// stereo, s16le, whole frames); `send(id, null)` if it ended by itself (the helper stopped).
function createProcessSound({ platform, release, dir, fs, spawn, appPid, send, log = () => {} }) {
    const helperPath = path.join(dir, HELPER);
    let current = null; // { id, child, killTimer }
    let nextId = 1;

    function available() {
        return platform === 'win32' && windowsBuild(release) >= MIN_BUILD && fs.existsSync(helperPath);
    }

    function stop() {
        if (!current) return;
        const { child } = current;
        current = null;
        if (!child.stdin.destroyed) child.stdin.end('stop\n');
        const timer = setTimeout(() => child.kill(), 2000);
        child.once('exit', () => clearTimeout(timer));
    }

    function start(target) {
        stop();
        if (!available()) return Promise.reject(Object.assign(new Error('Not available here'), { code: 'unsupported' }));
        let args;
        if (target?.kind === 'window' && /^\d+$/.test(String(target.hwnd ?? ''))) args = ['--sound', 'window', '--hwnd', String(target.hwnd)];
        else if (target?.kind === 'screen') args = ['--sound', 'screen', '--pid', String(appPid)];
        else return Promise.reject(Object.assign(new Error('Nothing chosen'), { code: 'bad_arguments' }));

        const id = nextId;
        nextId += 1;
        const child = spawn(helperPath, args, { windowsHide: true, stdio: ['pipe', 'pipe', 'pipe'] });
        const mine = { id, child };
        current = mine;
        child.stdin.on('error', () => {});
        let left = Buffer.alloc(0); // a part frame, until the rest comes
        child.stdout.on('data', (chunk) => {
            if (current !== mine) return;
            const bytes = left.length ? Buffer.concat([left, chunk]) : chunk;
            const whole = bytes.length - (bytes.length % BYTES_PER_FRAME);
            left = bytes.subarray(whole);
            if (whole > 0) send(id, new Uint8Array(bytes.buffer, bytes.byteOffset, whole).slice());
        });

        return new Promise((resolve, reject) => {
            let settled = false;
            const finish = (err) => {
                if (settled) return;
                settled = true;
                clearTimeout(timer);
                if (!err) {
                    resolve({ id, sampleRate: SAMPLE_RATE, channels: CHANNELS });
                    return;
                }
                if (current === mine) stop();
                reject(Object.assign(new Error(err.message), { code: err.code }));
            };
            const timer = setTimeout(() => finish({ code: 'timeout', message: 'The sound never started' }), START_TIMEOUT_MS);
            readline.createInterface({ input: child.stderr }).on('line', (line) => {
                let event;
                try {
                    event = JSON.parse(line);
                } catch {
                    return;
                }
                if (event?.event === 'started') finish(null);
                else if (event?.event === 'error') {
                    log(`${event.code}: ${event.message}`);
                    finish({ code: String(event.code ?? 'failed'), message: String(event.message ?? '') });
                }
            });
            child.on('error', (err) => finish({ code: 'helper_failed', message: err.message }));
            child.on('exit', () => {
                const wasLive = settled;
                finish({ code: 'exited', message: 'The sound helper stopped' });
                if (current !== mine) return;
                current = null;
                if (wasLive) send(id, null); // it ended by itself
            });
        });
    }

    return { available, start, stop };
}

module.exports = { createProcessSound, windowsBuild, MIN_BUILD };
