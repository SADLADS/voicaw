// Pictures under messages, in the native window: that they wait to be asked for, move, and rest when nobody sees them: node native/compare/pictures.mjs <folder for the pictures>
// (after: cargo build --features drive --example messages, and voicaw-decoder)
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdtempSync, readFileSync, readdirSync, readlinkSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startNative, until } from './drive.mjs';

const [out = '.'] = process.argv.slice(2);
const size = { width: 620, height: 620 };
const folder = mkdtempSync(join(tmpdir(), 'voicaw-pictures-'));
const make = (name, ...how) => execFileSync('convert', [...how, join(folder, name)]);
make('moving.gif', '-size', '300x150', '-delay', '20', '-loop', '0', 'xc:#ff0000', 'xc:#0000ff');
make('hqdefault.jpg', '-size', '480x360', 'xc:#00ff00');
make('small.png', '-size', '100x60', 'xc:#ff00ff');
const ok = (what) => console.log(`  ok   ${what}`);
const wait = (ms) => new Promise((done) => { setTimeout(done, ms); });

async function start(display, args, more = {}) {
  const app = await startNative({ program: 'examples/messages', args: ['dark', ...args], env: { PICTURES: folder, ...more }, size, display });
  const env = { ...process.env, DISPLAY: display };
  // How much of the window is in a colour.
  const count = (colour) => Number(execFileSync('sh', ['-c', `import -window root -crop ${size.width}x${size.height}+0+0 +repage -depth 8 ppm:- | convert - -fuzz 6% -fill black +opaque '${colour}' -fill white -opaque '${colour}' -format '%[fx:round(mean*w*h)]' info:`], { env }));
  const pid = readdirSync('/proc').find((one) => {
    try { return /^\d+$/.test(one) && readlinkSync(`/proc/${one}/exe`).endsWith('examples/messages') && readFileSync(`/proc/${one}/environ`, 'utf8').split('\0').includes(`DISPLAY=${display}`); } catch { return false; }
  });
  const threads = () => readdirSync(`/proc/${pid}/task`).filter((one) => {
    try { return readFileSync(`/proc/${pid}/task/${one}/comm`, 'utf8').trim() === 'picture'; } catch { return false; }
  }).length;
  const worked = () => { const all = readFileSync(`/proc/${pid}/stat`, 'utf8').split(') ')[1].split(' '); return Number(all[11]) + Number(all[12]); };
  return { ...app, pid, count, threads, worked };
}

async function moving() {
  const app = await start(':106', ['moving', 'youtube']);
  try {
    const seen = new Set();
    await until('both of its frames', () => {
      for (const colour of ['#ff0000', '#0000ff']) if (app.count(colour) > 40_000) seen.add(colour);
      return seen.size === 2;
    });
    ok('a picture moves, as large as it is');
    if (app.threads() !== 1) throw new Error(`${app.threads()} threads play it`);
    if (app.count('#00ff00') < 100_000) throw new Error('The video has no picture');
    await app.click([200, 480]);
    await until('the video to be opened', () => app.log().includes('pressed Link(Link { address: "https://youtu.be/dQw4w9WgXcQ"'));
    ok('a video has its picture, and opens in the browser where there is no web view');
    await app.click([200, 200]);
    await until('the picture to be opened', () => /pressed Gallery\(.*"https:\/\/pictures\.test\/moving\.gif"/.test(app.log()));
    ok('a picture opens');
    for (let n = 0; n < 24; n += 1) await app.key('alt+n');
    await until('nobody to play it', () => app.threads() === 0);
    await wait(300);
    const before = app.worked();
    await wait(2000);
    const took = app.worked() - before;
    if (took > 2) throw new Error(`It works for ${took * 10} ms in 2 s with nothing to show`);
    ok('it rests where nobody sees it');
    await app.wheel([300, 300], -30);
    await until('it to go on', () => app.threads() === 1 && app.count('#ff0000') > 40_000);
    ok('and goes on when they do');
  } finally { await app.close(); }
}

/** AVIF, which `voicaw-decoder` reads: one that moves (yellow in its second frame), one in tiles, one lying on its side. */
async function avif() {
  const names = ['moves', 'tiles', 'right', 'corner'];
  for (const name of names) copyFileSync(new URL(`../decoder/tests/samples/${name}.avif`, import.meta.url), join(folder, `${name}.avif`));
  const list = join(folder, 'messages.json');
  const texts = [...Array(12).fill('Words'), ...names.map((name) => `https://pictures.test/${name}.avif`)];
  writeFileSync(list, JSON.stringify(texts.map((text, n) => ({ by: 7, name: 'ann', at: 1766563200 + n * 3600, text }))));
  // The program looks for it beside itself, and examples are in a folder of their own.
  const beside = fileURLToPath(new URL('../target/debug/examples/voicaw-decoder', import.meta.url));
  const isOurs = !existsSync(beside);
  if (isOurs) symlinkSync('../voicaw-decoder', beside);
  const decoders = () => { try { return execFileSync('pgrep', ['-P', app.pid, '-f', `^${beside}`]).toString().trim().split('\n').length; } catch { return 0; } };
  let app;
  try {
    app = await start(':108', [], { MESSAGES: list });
    // A quarter of the tiles (420 wide here), of the one that's turned, and most of the one that's cut.
    await until('those that stay', () => app.count('#ff0000') > 0.95 * (210 * 105 + 48 * 80 + 80 * 48) && decoders() <= 1);
    await app.picture(join(out, 'pictures-avif.png'));
    ok('AVIF pictures are shown');
    await app.wheel([300, 300], -4);
    const seen = new Set();
    await until('the one that moves', () => seen.add(app.count('#ffff00') > 5000).size === 2);
    if (decoders() !== 1) throw new Error(`${decoders()} decoders`);
    ok('one moves, with one decoder');
    await app.wheel([300, 300], -40);
    await until('it to rest', () => decoders() === 0 && app.threads() === 0);
    ok('and rests where nobody sees it, without a decoder');
  } finally {
    await app?.close();
    if (isOurs) rmSync(beside);
  }
}

async function held() {
  const app = await start(':105', ['held']);
  try {
    await app.picture(join(out, 'pictures-held.png'));
    if (app.count('#ff00ff')) throw new Error('A picture nobody asked for');
    // Further up, where the small one is.
    await app.wheel([300, 300], -4);
    await app.picture(join(out, 'pictures-higher.png'));
    await app.click([185, 570]);
    await until('the picture', () => app.count('#ff00ff') > 5500);
    ok('one that waits is shown once it is asked for');
  } finally { await app.close(); }
}

async function bare() {
  const app = await start(':107', ['moving', 'youtube', 'bare']);
  try {
    await app.picture(join(out, 'pictures-bare.png'));
    await wait(500);
    if (app.threads() || ['#ff0000', '#0000ff', '#00ff00'].some(app.count)) throw new Error('There are pictures');
    ok('only links are shown where that is chosen');
  } finally { await app.close(); }
}

try {
  const done = await Promise.allSettled([moving(), held(), bare(), avif()]);
  for (const { reason } of done) if (reason) throw reason;
} finally { rmSync(folder, { recursive: true }); }
