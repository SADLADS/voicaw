// The list of messages with thousands in it, used in the native window: node native/compare/scrolling.mjs <folder for the pictures> [release]
// (after: cargo build --features drive --example messages; with `release`, built so, for how long a frame takes)
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { startNative, until } from './drive.mjs';

const [out = '.', build] = process.argv.slice(2);
const size = { width: 620, height: 900 };
const program = build ? '../release/examples/messages' : 'examples/messages';
const wait = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const app = await startNative({ program, args: ['dark', '5000'], env: { FRAMES: '1' }, size, display: ':101' });
const clipboard = () => execFileSync('python3', ['-c', "import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.clipboard_get(type='UTF8_STRING'), end='')"], { env: { ...process.env, DISPLAY: app.display } }).toString();
let pictures = 0;
const look = async (what) => {
  const path = join(out, `scrolling-${pictures += 1}-${what}.png`);
  await app.picture(path);
  return readFileSync(path);
};
// But the bar at the right, which gets shorter as there's more.
const isSame = (a, b, but = 14) => {
  const paths = [a, b].map((of) => join(out, `scrolling-${of}.png`));
  const found = execFileSync('sh', ['-c', `compare -metric AE -extract ${size.width - but}x${size.height}+0+0 "$1" "$2" null: 2>&1 || true`, 'sh', ...paths]).toString();
  return Number.parseFloat(found) === 0;
};
const asked = () => app.log().split('\n').filter((line) => line === 'asked').length;
const frames = () => app.log().split('\n').filter((line) => line.startsWith('frame ')).map((line) => Number(line.slice(6)) / 1000);
const told = (what, times) => {
  const sorted = times.toSorted((a, b) => a - b);
  const at = (part) => sorted[Math.floor((sorted.length - 1) * part)].toFixed(1);
  console.log(`  ${what}: ${times.length} frames, half within ${at(0.5)} ms, 99% within ${at(0.99)} ms, the longest ${at(1)} ms`);
};
try {
  const middle = [300, 450];
  await app.move([610, 880]);
  await look('end');
  await app.key('alt+n');
  await look('new');
  if (isSame('1-end', '2-new')) throw new Error('The new one is not shown');
  await app.key('alt+d');
  await look('gone');
  if (!isSame('1-end', '3-gone')) throw new Error('It is not as it was before the new one');
  ok('it follows the newest one');
  await app.wheel(middle, -3);
  await wait(400);
  await app.move([610, 880]);
  await look('up');
  await app.key('alt+n');
  await wait(100);
  await look('up-new');
  if (!isSame('4-up', '5-up-new')) throw new Error('A new one moved what is being read');
  ok('further up it stays where it is');
  await app.click([300, 500]);
  await app.move([610, 880]);
  await app.key('End');
  await wait(600);
  await look('down');
  if (!isSame('2-new', '6-down')) throw new Error('End does not go to the end');
  ok('End goes back to the newest one');

  let before = frames().length;
  const pages = asked();
  for (let n = 0; n < 60; n += 1) { await app.wheel(middle, -5); await wait(30); }
  await until('older ones', () => asked() > pages + 4);
  told('up through thousands', frames().slice(before));
  await wait(600);
  await app.move([610, 880]);
  await look('older');
  before = frames().length;
  await wait(1000);
  if (frames().length > before + 1) throw new Error(`It goes on drawing: ${frames().length - before} frames in a second`);
  ok('and then it rests');

  // From the middle to past the top edge, and held there.
  await app.drag([300, 500], [300, 2], 1200);
  await app.key('ctrl+c');
  await wait(200);
  const lines = clipboard().split('\n').filter((line) => /^\d+: /.test(line)).map((line) => Number.parseInt(line, 10));
  if (lines.length < 13 || lines.some((line, at) => at && line <= lines[at - 1])) throw new Error(`It copied ${lines.length} messages: ${lines}`);
  ok(`held past the edge, it goes on selecting (${lines.length} messages)`);

  before = frames().length;
  for (const width of [600, 560, 520, 480, 520, 560, 600, 620]) { await app.resize({ width, height: 900 }); await wait(60); }
  await wait(500);
  told('while the window is made narrower and wider', frames().slice(before));
} finally {
  await app.close();
}
console.log('all good');
