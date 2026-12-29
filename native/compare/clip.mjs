// Videos in messages in the native window, played for real (without speakers), from a store on this computer and
// encrypted by today's app: node native/compare/clip.mjs <folder for the pictures>
// (after: cargo build --features drive --example messages, and voicaw-decoder)
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startNative, until } from './drive.mjs';
import { startStore } from './store.mjs';

const [out = '.'] = process.argv.slice(2);
const size = { width: 620, height: 1080 };
const folder = mkdtempSync(join(tmpdir(), 'voicaw-clip-'));
const ok = (what) => console.log(`  ok   ${what}`);
const wait = (ms) => new Promise((done) => { setTimeout(done, ms); });
const check = (is, what) => { if (!is) throw new Error(what); };
const poster = (colour) => execFileSync('convert', ['-size', '320x180', `xc:${colour}`, 'png:-']);
/** Twenty seconds that get brighter by 10 in each. Its index is at its end. */
const film = () => {
  const path = join(folder, 'film.mp4');
  if (!existsSync(path)) execFileSync('ffmpeg', ['-loglevel', 'error', '-f', 'lavfi', '-i', "color=black:s=320x180:r=25:d=20,format=gray,geq=lum='20+10*N/25'", '-f', 'lavfi', '-i', 'anullsrc=r=48000:d=20', '-shortest', '-vf', 'scale=out_range=tv,format=yuv420p', '-c:v', 'libx264', '-g', '25', '-b:v', '3M', '-minrate', '3M', '-bufsize', '3M', '-x264-params', 'nal-hrd=cbr:force-cfr=1', '-c:a', 'aac', path]);
  return readFileSync(path);
};

const store = await startStore();
const about = { t: 'video/mp4', w: 320, h: 180, d: 20 };
const film20 = film();
const texts = [
  await store.add('first', film20, about, poster('#ff00ff')),
  await store.add('second', film20, about, poster('#00ff00')),
  await store.add('hidden', film20, { ...about, sp: 1 }, poster('#0000ff')),
  await store.add('gone', film20, about, poster('#ffff00')),
];
const gone = store.files.get('/uploads/gone.bin');
store.files.delete('/uploads/gone.bin');
const list = join(folder, 'messages.json');
writeFileSync(list, JSON.stringify(texts.map((text, n) => ({ by: 7, name: 'ann', at: 1766563200 + n, text: `![${n}.mp4](${text})` }))));
const asks = (name) => store.asked.filter(({ url }) => url === `/uploads/${name}.bin`);

// The program looks for it beside itself, and examples are in a folder of their own.
const beside = fileURLToPath(new URL('../target/debug/examples/voicaw-decoder', import.meta.url));
const isOurs = !existsSync(beside);
if (isOurs) symlinkSync('../voicaw-decoder', beside);
let app;
try {
  const display = ':110';
  app = await startNative({ program: 'examples/messages', args: ['dark'], env: { MESSAGES: list, STORE: store.at }, size, display });
  const env = { ...process.env, DISPLAY: display };
  const place = (colour) => {
    const said = execFileSync('sh', ['-c', `import -window root -crop ${size.width}x${size.height}+0+0 +repage -depth 8 ppm:- | convert - -fuzz 6% -fill black +opaque '${colour}' -trim -format '%wx%h%O' info:`], { env, stdio: ['ignore', 'pipe', 'ignore'] }).toString();
    const [, width, height, x, y] = (said.match(/(\d+)x(\d+)\+(\d+)\+(\d+)/) ?? []).map(Number);
    return width > 200 && { x, y, width, height };
  };
  /** How far it is, in seconds, by its brightness near its corner. */
  const at = ({ x, y }) => {
    const [red, green, blue] = execFileSync('import', ['-window', 'root', '-crop', `1x1+${x + 40}+${y + 40}`, '+repage', '-depth', '8', 'rgb:-'], { env });
    return Math.max(red, green, blue) - Math.min(red, green, blue) > 12 ? null : (red - 20) / 10;
  };
  const decoders = () => { try { return execFileSync('pgrep', ['-f', `^${beside}`]).toString().trim().split('\n').length; } catch { return 0; } };
  const middle = ({ x, y, width, height }) => [x + width / 2, y + height / 2];
  // Away from it afterwards.
  const press = async (box) => { await app.click(middle(box)); await app.move([600, 10]); };

  const first = await until('the first poster', () => place('#ff00ff'));
  const second = await until('the second', () => place('#00ff00'));
  const last = await until('the last', () => place('#ffff00'));
  check(first.width === 320 && first.height === 180, `It is ${first.width} by ${first.height}`);
  await app.picture(join(out, 'clip.png'));
  check(!['first', 'second', 'hidden', 'gone'].some((name) => asks(name).length) && !decoders(), 'A video is fetched before it is played');
  ok('only their posters are fetched');

  await press(first);
  await until('it to play', () => at(first) > 0.5);
  const began = [Date.now(), at(first)];
  await wait(2000);
  const speed = (at(first) - began[1]) / ((Date.now() - began[0]) / 1000);
  check(speed > 0.85 && speed < 1.15, `It plays ${speed} times as fast`);
  const fetched = asks('first').length;
  const whole = store.files.get('/uploads/first.bin').length;
  const bytes = asks('first').reduce((sum, { headers }) => { const [from, to] = headers.range.slice(6).split('-').map(Number); return sum + to - from + 1; }, 0);
  check(fetched && bytes < whole * 0.8, `${bytes} of ${whole} bytes are fetched`);
  ok(`it plays while it comes: ${Math.round((100 * bytes) / whole)} % is fetched after ${at(first).toFixed(1)} of 20 s`);

  await press(first);
  await wait(200);
  const paused = at(first);
  await wait(700);
  check(at(first) === paused, 'It is not paused');
  await app.key('Right');
  await until('5 seconds on', () => Math.abs(at(first) - paused - 5) < 0.3);
  await app.key('Left');
  await until('5 seconds back', () => Math.abs(at(first) - paused) < 0.3);
  await app.picture(join(out, 'clip-paused.png'));
  await app.key('space');
  await until('it to go on', () => at(first) > paused + 0.4);
  ok('it is paused by pressing it, goes 5 seconds with the arrow keys and on with space');

  await press(second);
  await until('the second to play', () => at(second) > 0.5);
  const stays = at(first);
  await wait(700);
  check(at(first) === stays && stays > 1, 'Both play');
  check(decoders() === 1, `${decoders()} decoders`);
  await press(first);
  await until('the first to go on', () => at(first) > stays + 0.3);
  check(at(first) < stays + 3, 'It does not go on where it was');
  ok('another one that starts stops it where it is, with one decoder for both');
  await press(first);

  // Between the second and the last.
  const hidden = { ...second, y: (second.y + last.y) / 2 };
  check(!place('#0000ff'), 'A spoiler is seen');
  await press(hidden);
  const shown = await until('its poster', () => place('#0000ff'));
  check(!asks('hidden').length, 'It is fetched once it is uncovered');
  await press(shown);
  await until('it to play', () => at(shown) > 0.3);
  await press(shown);
  ok('a spoiler has its poster once it is pressed, then plays');

  await press(last);
  await until('it to be asked for', () => asks('gone').length);
  await wait(500);
  await app.picture(join(out, 'clip-failed.png'));
  const before = asks('gone').length;
  store.files.set('/uploads/gone.bin', gone);
  // Beside its middle, under the words: Retry, then what saves it.
  await app.click([last.x + last.width / 2 - 25, last.y + 90 + 35]);
  await until('it to be asked for again', () => asks('gone').length > before);
  await app.move([600, 10]);
  await until('it to play', () => at(last) > 0.3);
  ok('one that could not be had says so, and is tried again');
} finally {
  await app?.close();
  if (isOurs) rmSync(beside);
  store.close();
  rmSync(folder, { recursive: true });
}
process.exit(0);
