// Voice messages in the native window, played for real (without speakers it goes by the clock), from a store on this
// computer and encrypted by today's app: node native/compare/voice.mjs <folder for the pictures>
// (after: cargo build --features drive --example messages, and voicaw-decoder)
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startNative, until } from './drive.mjs';
import { startStore } from './store.mjs';

const [out = '.'] = process.argv.slice(2);
const size = { width: 620, height: 400 };
const folder = mkdtempSync(join(tmpdir(), 'voicaw-voice-'));
const ok = (what) => console.log(`  ok   ${what}`);
const wait = (ms) => new Promise((done) => { setTimeout(done, ms); });
const check = (is, what) => { if (!is) throw new Error(what); };

/** A tone of so many seconds, as a WAV. */
function tone(seconds) {
  const rate = 8000;
  const samples = Buffer.alloc(seconds * rate * 2);
  for (let n = 0; n < seconds * rate; n++) samples.writeInt16LE(Math.sin(n / 5) * 9000, n * 2);
  const head = Buffer.alloc(44);
  head.write('RIFF'); head.writeUInt32LE(36 + samples.length, 4); head.write('WAVEfmt ', 8);
  head.writeUInt32LE(16, 16); head.writeUInt16LE(1, 20); head.writeUInt16LE(1, 22);
  head.writeUInt32LE(rate, 24); head.writeUInt32LE(rate * 2, 28); head.writeUInt16LE(2, 32); head.writeUInt16LE(16, 34);
  head.write('data', 36); head.writeUInt32LE(samples.length, 40);
  return Buffer.concat([head, samples]);
}

let letGo;
const mayGo = new Promise((done) => { letGo = done; });
const store = await startStore((url) => url.includes('first') && mayGo);
const loud = Buffer.alloc(80, 255).toString('base64url');
const about = (d) => ({ t: 'audio/wav', d, vm: 1, wf: loud });
const texts = [await store.add('first', tone(20), about(20)), await store.add('second', tone(20), about(20)), await store.add('short', tone(1), about(1)), await store.add('gone', tone(1), about(1))];
store.files.delete('/uploads/gone.bin');
const list = join(folder, 'messages.json');
writeFileSync(list, JSON.stringify(texts.map((text, n) => ({ by: 7, name: 'ann', at: 1766563200 + n, text: `![${n}.wav](${text})` }))));

// The program looks for it beside itself, and examples are in a folder of their own.
const beside = fileURLToPath(new URL('../target/debug/examples/voicaw-decoder', import.meta.url));
const isOurs = !existsSync(beside);
if (isOurs) symlinkSync('../voicaw-decoder', beside);
let app;
try {
  const display = ':109';
  app = await startNative({ program: 'examples/messages', args: ['dark'], env: { MESSAGES: list, STORE: store.at }, size, display });
  const env = { ...process.env, DISPLAY: display };
  /** All that's in the accent's colour, as [x, y, how many], by row of 58 pixels. */
  const look = () => {
    const pixels = execFileSync('import', ['-window', 'root', '-crop', `${size.width}x${size.height}+0+0`, '+repage', '-depth', '8', 'rgb:-'], { env, maxBuffer: 1 << 26 });
    return (x, y) => pixels.subarray((y * size.width + x) * 3, (y * size.width + x) * 3 + 3);
  };
  const isAccent = ([red, green, blue]) => Math.abs(red - 0x6a) + Math.abs(green - 0x52) + Math.abs(blue - 0xc9) < 12;
  // Its play buttons: the accent's runs in the column just inside their left edges.
  let buttons = [];
  await until('four play buttons', () => {
    const at = look();
    for (let x = 0; x < 200; x++) {
      buttons = [];
      for (let y = 0, from = null; y < size.height; y++) {
        const is = isAccent(at(x, y));
        if (is && from == null) from = y;
        if (!is && from != null) { if (y - from > 25) buttons.push([x, (from + y) / 2]); from = null; }
      }
      if (buttons.length === 4) return true;
    }
    return false;
  });
  // It's 34 wide, and this is near its left edge; the bars begin 10 after it.
  const left = buttons[0][0] - 5;
  // Away from it afterwards: its hint would lie over the bars.
  const play = async (n) => { await app.click([left + 17, buttons[n][1]]); await app.move([500, 20]); };
  /** How many of its 40 bars are filled. */
  const filled = (n) => {
    const at = look();
    let bars = 0;
    for (let x = left + 40, was = false; x < left + 250; x++) {
      const is = isAccent(at(x, Math.round(buttons[n][1])));
      if (is && !was) bars++;
      was = is;
    }
    return bars;
  };
  const decoders = () => { try { return execFileSync('pgrep', ['-f', `^${beside}`]).toString().trim().split('\n').length; } catch { return 0; } };

  await app.picture(join(out, 'voice.png'));
  check(!store.asked.length, 'It is fetched before anybody wants to hear it');
  await play(0);
  await until('half of it', () => store.asked.length === 1);
  await wait(300);
  execFileSync('import', ['-window', 'root', join(out, 'voice-loading.png')], { env });
  check(filled(0) === 0, 'It plays before it is there');
  letGo();
  await until('it to play', () => filled(0) >= 2);
  ok('it is fetched once it is played, then plays');
  await play(1);
  await until('the second to play', () => filled(1) >= 1);
  const stays = filled(0);
  await wait(1200);
  check(filled(0) === stays && filled(1) >= 2, 'Both play');
  check(decoders() === 1, `${decoders()} decoders`);
  ok('another one that starts stops it, with one decoder for both');

  // Its wave goes from 44 after the left edge to the time: found by filling it.
  const from = left + 44;
  await app.click([from + 60, buttons[1][1]]);
  const third = await until('it to go there', () => { const now = filled(1); return now > 6 && now; });
  await app.drag([from + 60, buttons[1][1]], [from + 120, buttons[1][1]], 200);
  await until('it to be dragged on', () => filled(1) > third + 8);
  ok('it goes to where it is pressed, and dragged to');
  await play(1);
  await wait(200);
  const paused = filled(1);
  await wait(900);
  check(filled(1) === paused, 'It is not paused');
  await app.click([from + 20, buttons[1][1]]);
  await wait(200);
  const before = filled(1);
  await app.key('Right');
  await until('5 seconds on', () => filled(1) === before + 10);
  await app.key('Left');
  await until('5 seconds back', () => filled(1) === before);
  ok('it is paused, and the arrow keys go 5 seconds');

  // The speed's button is before the last, which saves: 340 wide in all.
  const speed = [left - 10 + 340 - 11 - 27 - 10 - 19, buttons[1][1]];
  await app.click(speed);
  await app.click(speed);
  await play(1);
  const [began, was] = [Date.now(), filled(1)];
  await until('8 more bars', () => filled(1) >= was + 8);
  const took = Date.now() - began;
  // Half a second each, at twice the speed a quarter.
  check(took > 1500 && took < 2600, `Twice as fast took ${took} ms`);
  await app.picture(join(out, 'voice-paused.png')).catch(() => {});
  ok('twice as fast is twice as fast');

  await play(2);
  await until('all of the short one', () => filled(2) > 25);
  await until('its start again', () => filled(2) === 0);
  ok('at its end it is at its start again');
  await play(3);
  await until('the last to be asked for', () => store.asked.some(({ url }) => url.includes('gone')));
  await wait(300);
  await app.picture(join(out, 'voice-failed.png'));
  check(store.asked.filter(({ url }) => url.includes('first')).length === 1, 'It is fetched again');
  ok('each is fetched once');

  // One that was sent as a file, and can't be had at first: it's streamed, and tried again.
  await app.close();
  const late = await store.add('late', tone(20), { t: 'audio/wav', d: 20 });
  const kept = store.files.get('/uploads/late.bin');
  store.files.delete('/uploads/late.bin');
  writeFileSync(list, JSON.stringify([{ by: 7, name: 'ann', at: 1766563200, text: `![late.wav](${late})` }]));
  app = await startNative({ program: 'examples/messages', args: ['dark'], env: { MESSAGES: list, STORE: store.at }, size, display });
  const asks = () => store.asked.filter(({ url }) => url.includes('late')).length;
  await app.place('play late.wav');
  await app.picture(join(out, 'sound.png'));
  check(!asks(), 'It is fetched before anybody wants to hear it');
  await app.click('play late.wav');
  await until('it to be asked for', asks);
  await wait(500);
  await app.picture(join(out, 'sound-failed.png'));
  const asked = asks();
  store.files.set('/uploads/late.bin', kept);
  await app.click('play late.wav');
  await until('it to be asked for again', () => asks() > asked);
  await app.move([500, 300]);
  await wait(1500);
  await app.picture(join(out, 'sound-again.png'), { moves: true });
  check(app.has('sound late.wav'), 'it is still a player');
  ok('a sound sent as a file that could not be had is tried again');
} finally {
  await app?.close();
  if (isOurs) rmSync(beside);
  store.close();
  rmSync(folder, { recursive: true });
}
process.exit(0);
