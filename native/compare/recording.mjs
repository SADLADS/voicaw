// A voice message recorded in the native app from a pretend microphone, sent to somebody in today's app and played by Chrome, and
// how the recorder looks beside today's: node native/compare/recording.mjs <folder for the pictures> [themes]
// (after: cargo build -p voicaw-decoder --bins, then cargo build -p voicaw-app --features drive --example chat)
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { decryptChunkedAttachment } from '../../client/src/services/chunkedAttachment.js';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, until } from './drive.mjs';
import { page as html, todaysComposer, todaysRecorder } from './message.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const folder = mkdtempSync(join(tmpdir(), 'voicaw-recording-'));
const beside = here('../target/debug/examples/voicaw-decoder');
const isOurs = !existsSync(beside);
if (isOurs) symlinkSync('../voicaw-decoder', beside);

// A sound server of its own, with a microphone that hears what's played in the "room". The computer's isn't touched.
mkdirSync(join(folder, 'pulse'), { mode: 0o700 });
const socket = join(folder, 'pulse/native');
const env = { XDG_RUNTIME_DIR: folder, PULSE_SERVER: `unix:${socket}`, ALSA_CONFIG_PATH: '/dev/null' };
const all = { ...process.env, ...env, HOME: folder, XDG_CONFIG_HOME: join(folder, 'config') };
const children = [];
const start = (...command) => { const child = spawn(command[0], command.slice(1), { env: all, stdio: 'ignore' }); children.push(child); return child; };
const pactl = (...what) => execFileSync('pactl', what, { env: all, stdio: ['ignore', 'pipe', 'ignore'] }).toString();
const SAID = here('../vectors/data/sound-in.s16');
const said = readFileSync(SAID);
const speaks = () => start('paplay', '--raw', '--rate=48000', '--channels=1', '--format=s16le', '--device=room', SAID);
let one;
const browser = await launchChrome(BARS);
let app;
const [WIDTH, HEIGHT] = [620, 180];
try {
  start('pulseaudio', '-n', '--daemonize=no', '--exit-idle-time=-1', '--use-pid-file=no', '-L', `module-native-protocol-unix auth-anonymous=1 socket=${socket}`);
  await until('a sound server', () => { try { return pactl('info'); } catch { return false; } });
  pactl('load-module', 'module-null-sink', 'sink_name=room', 'rate=48000', 'channels=1');
  pactl('load-module', 'module-null-sink', 'sink_name=speakers', 'rate=48000');
  pactl('load-module', 'module-remap-source', 'master=room.monitor', 'source_name=mic');
  pactl('set-default-sink', 'speakers');
  pactl('set-default-source', 'mic');
  // A pretend one that nobody listens to takes up to two seconds to begin: somebody always does.
  start('parec', '--raw', '--latency-msec=10', '--device=mic', '/dev/null');
  const listeners = () => pactl('list', 'short', 'source-outputs').split('protocol-native').length - 1;
  await until('the room', () => listeners() === 1);
  const listens = () => listeners() === 2;
  one = await pair(3403, ':117');
  const { ann, does, open } = one;
  const theirs = async () => (await does('read', ann)).map((it) => it.plaintext);
  const record = async (theme) => {
    await app.click('add');
    // The lowest one of three.
    const [x, y, width, height] = await app.place('menu');
    await app.click([x + width / 2, y + height * 0.8]);
    await app.place('recorder', theme);
    await until('the microphone', listens);
  };

  // ---- how it looks
  const levels = Array.from({ length: 60 }, (_, n) => 0.1 + 0.09 * Math.sin(n / 3));
  const [empty] = await todaysComposer([{ typed: ' ' }]);
  const take = { url: '', duration: 3, waveform: Uint8Array.from({ length: 64 }, (_, n) => 120 + 100 * Math.sin(n / 5)), file: { name: 'voice-message.webm' } };
  const shown = await todaysRecorder([{ phase: 'recording', seconds: 3.2, levels }, { phase: 'review', seconds: 3, take }]);
  const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT }, reducedMotion: 'reduce' });
  const both = async (theme, name, bar) => {
    const picture = (whose) => join(out, `recording-${theme}-${name}-${whose}.png`);
    // It moves: one picture, whatever comes next.
    execFileSync('import', ['-window', 'root', '-crop', `${WIDTH}x${HEIGHT}+0+${632 - HEIGHT}`, '+repage', picture('native')], { env: { ...process.env, DISPLAY: app.display } });
    const inside = empty.replace(/(<form[^>]*>).*(<\/form>)/s, (_, from, to) => `${from}${bar}${to}`);
    writeFileSync(join(folder, 'page.html'), html(theme, inside).replace('</style><body>', ` #at { padding: 0 !important; height: ${HEIGHT}px !important; } .vc-column { height: 100%; display: flex; flex-direction: column; } .dm-message-wrapper { flex: 1; } </style><body>`));
    await page.goto(`file://${join(folder, 'page.html')}`);
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: picture('today') });
    console.log(`${picture('both')}: ${sideBySide(picture('native'), picture('today'), picture('both')).toFixed(1)}% differs`);
  };
  for (const theme of themes) {
    app = await open(theme, theme, 'yes', env);
    await app.click('message-box');
    await record();
    speaks();
    await wait(3000);
    await app.move([300, 200]);
    await both(theme, 'going', shown[0]);
    await app.click('stop-recording');
    await app.gone('stop-recording');
    await app.move([300, 200]);
    await wait(300);
    await both(theme, 'done', shown[1]);
    if (theme !== themes.at(-1)) { await app.close(); }
  }

  // ---- what happens
  await until('the microphone to be off', () => !listens());
  check(true, 'the microphone is off once it is stopped');
  const plays = () => pactl('list', 'short', 'sink-inputs').includes('protocol-native');
  await until('it to be quiet', () => !plays());
  const [left, top, , high] = await app.place('recorder');
  await app.click([left + 85, top + high / 2]);
  await until('it to be played', plays);
  check(true, 'it can be listened to before it is sent');
  // Wherever the keyboard is.
  await app.click([300, 100]);
  await app.key('Escape');
  await app.gone('recorder');
  await app.type('typed ');
  check((await theirs()).length === 0, 'one that is deleted is not sent');
  await record();
  await app.key('Escape');
  await until('the microphone to be off', () => !listens());
  await app.type('before');
  const speaking = Date.now();
  await record();
  speaks();
  await wait(5000);
  // Its button has the keyboard.
  await app.key('Return');
  const lasted = (Date.now() - speaking) / 1000;
  await app.gone('recorder');
  await until('it to have arrived', async () => (await theirs()).length === 1);
  const [text] = await theirs();
  const about = new URLSearchParams(text.match(/#([^)]+)\)$/)[1]);
  const length = Number(about.get('d'));
  check(text.startsWith('![voice-message.webm](') && about.get('vm') === '1' && /^[\w-]{86}$/.test(about.get('wf')), 'it arrives as a voice message');
  check(length > 4.9 && length < lasted, `as long as it took (${length} s)`);
  await fetch(`${one.store}/__reads/clear`);
  await wait(800);
  await app.picture(join(out, 'recording-sent.png'));
  check((await (await fetch(`${one.store}/__reads`)).json()).length === 0, 'and nothing of it is fetched');
  await app.key('Return');
  await until('what was typed', async () => (await theirs()).length === 2);
  check((await theirs())[1] === 'typed before', 'what was typed is still there');

  // As ben's Chrome has it.
  const stored = await (await fetch(text.match(/\((http[^#]+)#/)[1])).arrayBuffer();
  const file = Buffer.from(await (await decryptChunkedAttachment(stored, about.get('k'), about.get('n'), Number(about.get('s')))));
  writeFileSync(join(out, 'recording.webm'), file);
  const probe = JSON.parse(execFileSync('ffprobe', ['-v', 'error', '-show_format', '-show_streams', '-of', 'json', join(out, 'recording.webm')]));
  check(probe.streams[0].codec_name === 'opus' && Math.abs(probe.format.duration - length) < 0.06, 'FFmpeg reads it without a word');
  await page.goto('about:blank');
  const heard = await page.evaluate(async (base64) => {
    const bytes = Uint8Array.from(atob(base64), (one) => one.charCodeAt(0));
    const audio = new Audio(URL.createObjectURL(new Blob([bytes], { type: 'audio/webm;codecs=opus' })));
    await new Promise((done, failed) => { audio.onloadedmetadata = done; audio.onerror = () => failed(new Error(audio.error.message)); });
    audio.currentTime = 3;
    await new Promise((done) => { audio.onseeked = done; });
    const sound = await new OfflineAudioContext(1, 48000, 48000).decodeAudioData(bytes.buffer);
    return { duration: audio.duration, at: audio.currentTime, samples: [...sound.getChannelData(0)].map((one) => Math.round(one * 1e4)) };
  }, file.toString('base64'));
  check(Math.abs(heard.duration - length) < 0.06 && heard.at === 3, `Chrome knows its length (${heard.duration} s) and goes anywhere in it`);

  // The same words, by how loud each 20 ms is, wherever they begin.
  const loud = (samples) => Array.from({ length: Math.floor(samples.length / 960) }, (_, n) => Math.log10(1e-3 + Math.sqrt(samples.slice(n * 960, n * 960 + 960).reduce((sum, it) => sum + it * it, 0) / 960)));
  const source = loud([...new Int16Array(said.buffer, said.byteOffset, said.length / 2)].map((it) => it / 32768));
  const got = loud(heard.samples.map((it) => it / 1e4));
  const like = (a, b) => {
    const mean = (all_) => all_.reduce((sum, it) => sum + it, 0) / all_.length;
    const [x, y] = [mean(a), mean(b)];
    const sum = (f) => a.reduce((total, _, n) => total + f(a[n] - x, b[n] - y), 0);
    return sum((p, q) => p * q) / Math.sqrt(sum((p) => p * p) * sum((p, q) => q * q));
  };
  const span = Math.min(150, source.length - 1);
  const best = Math.max(...Array.from({ length: Math.max(1, got.length - span) }, (_, from) => like(source.slice(0, span), got.slice(from, from + span))));
  check(best > 0.7, `what was said is what is heard (${best.toFixed(2)})`);

  // No microphone at all.
  children[0].kill();
  await wait(500);
  await app.click('add');
  const [x, y, width, height] = await app.place('menu');
  await app.click([x + width / 2, y + height * 0.8]);
  await until('it to say so', () => app.has('said'));
  await app.gone('recorder');
  await wait(300);
  await app.picture(join(out, 'recording-none.png'));
  await app.type('still');
  await app.key('Return');
  await until('typing to go on', async () => (await theirs()).at(-1) === 'still');
  check(true, 'without a microphone it says so, and typing goes on');
} finally {
  await app?.close();
  await browser.close();
  await one?.close();
  for (const child of children.reverse()) if (child.exitCode === null && child.signalCode === null) { child.kill(); await once(child, 'exit'); }
  if (isOurs) rmSync(beside);
  rmSync(folder, { recursive: true, force: true });
}
console.log('all good');
