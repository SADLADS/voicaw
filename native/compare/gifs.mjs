// Picking GIFs in the native app, beside today's picker: node native/compare/gifs.mjs <folder for the pictures> [themes]
// Klipy isn't asked: a server between answers for it, and the pictures are made here.
// (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, until } from './drive.mjs';
import { page as html, todaysGifs } from './message.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const [PORT, GIFS] = [3406, 3409];
const [WIDTH, HEIGHT] = [460, 400];
const folder = mkdtempSync(join(tmpdir(), 'voicaw-gifs-'));
const files = join(folder, 'files');
mkdirSync(files);

const shapes = [[220, 124], [220, 220], [220, 300], [180, 220], [220, 90], [220, 165]];
const gifs = Array.from({ length: 45 }, (_, n) => {
  const [previewWidth, previewHeight] = shapes[(n * 7) % shapes.length];
  const file = join(files, `small${n}.webp`);
  const still = ['-size', `${previewWidth}x${previewHeight}`, `gradient:hsl(${n * 40 % 360},70%,60%)-hsl(${(n * 40 + 90) % 360},70%,30%)`];
  // One moves, further down.
  execFileSync('convert', n === 9 ? ['-delay', '10', ...still, '(', '+clone', '-negate', ')', '-loop', '0', file] : [...still, file]);
  const url = `https://static.klipy.com/${n}.webp`;
  return { id: `${n}`, title: n === 3 ? '' : `Gif ${n}`, url, width: previewWidth * 2, height: previewHeight * 2, preview: `https://static.klipy.com/small${n}.webp`, previewWidth, previewHeight };
});
const PAGE = 15;

// What was asked for, and what came of it.
let asked = [];
const server = http.createServer((request, response) => {
  const url = new URL(request.url, 'http://here');
  const say = (status, body) => { asked.push(`${request.method} ${url.pathname.slice(5)}${url.search} ${status}`); response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(body)); };
  if (url.pathname.startsWith('/api/gifs/')) {
    const wanted = url.searchParams.get('q');
    const page = Number(url.searchParams.get('page'));
    if (wanted === 'broken') return say(400, { error: "Couldn't reach the GIF service" });
    const found = wanted === null ? gifs : wanted === 'gif 1&2' ? gifs.slice(20, 23) : [];
    return say(200, { gifs: found.slice((page - 1) * PAGE, page * PAGE), next: found.length > page * PAGE ? page + 1 : null });
  }
  if (request.method === 'PUT' && url.pathname.endsWith('/1')) return setTimeout(() => say(400, { error: 'You can keep up to 500 favourite GIFs' }), 2500);
  // The real one has the favourites.
  const on = http.request({ host: '127.0.0.1', port: PORT, path: request.url, method: request.method, headers: request.headers }, (answer) => {
    asked.push(`${request.method} ${url.pathname.slice(5)} ${answer.statusCode}`);
    response.writeHead(answer.statusCode, answer.headers);
    answer.pipe(response);
  });
  request.pipe(on);
}).listen(GIFS, '127.0.0.1');
const answered = (what) => until(what, () => asked.includes(what));

const today = await todaysGifs(gifs.slice(0, PAGE), [gifs[2], gifs[0]], files);
const one = await pair(PORT, ':119');
const { ann, does, close } = one;
const browser = await launchChrome(BARS);
let app;
try {
  await does('write', ann, 'theirs');
  const theirs = async () => (await does('read', ann)).map((it) => it.plaintext);
  const open = (theme, more = {}) => one.open(theme, theme, 'yes', { GIFS: `http://127.0.0.1:${GIFS}`, GIF_FILES: files, ...more });
  const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT }, reducedMotion: 'reduce' });
  const beside = async (theme, name) => {
    const [x, y, width, height] = await app.place('emoji-picker');
    const [ours, theirs_, both] = ['native', 'today', 'both'].map((whose) => join(out, `gifs-${theme}-${name}-${whose}.png`));
    await app.move([100, 60]);
    await wait(400);
    await app.picture(ours);
    execFileSync('convert', [ours, '-crop', `${WIDTH}x${HEIGHT}+${Math.round(x + width + 11 - WIDTH)}+${Math.round(y + height + 11 - HEIGHT)}`, '+repage', ours]);
    writeFileSync(join(folder, 'page.html'), html(theme, today[name]).replace('</style><body>', ` #at { padding: 0 !important; height: ${HEIGHT}px !important; } .emoji-picker { right: 10px !important; bottom: 10px !important; max-height: none !important; height: ${height + 2}px !important; } </style><body>`));
    await page.goto(`file://${join(folder, 'page.html')}`);
    await page.evaluate(() => { document.querySelector('.emoji-picker-search').focus(); return Promise.all([document.fonts.ready, new Promise((done) => { setTimeout(done, 400); }), ...[...document.images].map((it) => { it.loading = 'eager'; return it.decode().catch(() => {}); })]); });
    await page.screenshot({ path: theirs_ });
    console.log(`${both}: ${sideBySide(ours, theirs_, both).toFixed(1)}% differs`);
  };

  // ---- what happens, in the first
  app = await open(themes[0], { ASKS: 'yes' });
  await app.shows('the message', ([, , now]) => now.length === 1);
  await app.type('typed');
  await app.key('F3');
  await app.click('emoji');
  await app.click('gifs-tab');
  await app.place('accept');
  await beside(themes[0], 'warning');
  check(asked.length === 0, 'nothing is asked for before it may be');
  await app.click('accept');
  await answered('GET gifs/trending?page=1 200');
  await answered('GET gif-favorites 200');
  await app.place('first-gif');
  await wait(300);
  check(!asked.some((it) => it.includes('page=2')), 'no more than what fills it');
  // The star, which the server keeps, and one it refuses.
  await app.move('first-gif');
  await app.click('first-star');
  await answered('PUT gif-favorites/0 204');
  await app.wheel('gifs', 3);
  await app.wheel('gifs', 30);
  await answered('GET gifs/trending?page=2 200');
  await app.wheel('gifs', 60);
  await answered('GET gifs/trending?page=3 200');
  await app.wheel('gifs', 90);
  await wait(400);
  await app.picture(join(out, 'gifs-end.png'));
  check(asked.filter((it) => it.includes('trending')).length === 3, 'more come as they are neared, each page once');
  asked = [];
  await app.click('emoji-search');
  for (const letter of 'gif 1&2') await app.type(letter);
  await answered('GET gifs/search?q=gif+1%262&page=1 200');
  check(asked.length === 1, 'a search is only sent once');
  await app.gone('trending');
  await app.picture(join(out, 'gifs-found.png'));
  await app.key('Return');
  check(app.has('emoji-picker'), 'Enter picks none');
  await app.click('gifs-tab');
  await app.type('nothing');
  await answered('GET gifs/search?q=nothing&page=1 200');
  await wait(300);
  await app.picture(join(out, 'gifs-none.png'));
  await app.click('gifs-tab');
  await app.type('broken');
  await answered('GET gifs/search?q=broken&page=1 400');
  await wait(300);
  await app.picture(join(out, 'gifs-broken.png'));

  // By the keyboard: the second in the first column, its star too; that's refused.
  asked = [];
  await app.click('gifs-tab');
  await answered('GET gifs/trending?page=1 200');
  await wait(300);
  await app.click('trending');
  for (let n = 0; n < 2; n += 1) await app.key('Tab');
  await app.picture(join(out, 'gifs-keyboard.png'));
  await app.key('Tab');
  await app.key('Return');
  await answered('DELETE gif-favorites/0 204');
  await app.key('Return');
  await until('it to be one again', () => asked.filter((it) => it === 'PUT gif-favorites/0 204').length === 1);
  for (let n = 0; n < 21; n += 1) await app.key('Tab');
  await wait(400);
  await app.picture(join(out, 'gifs-tabbed.png'));
  await app.click('favourites');
  await wait(300);
  const [x, y] = await app.place('first-gif');
  await app.picture(join(out, 'gifs-favourites.png'));
  await app.click([x + 30, y + 30]);
  await app.gone('emoji-picker');
  await until('it to have arrived', async () => (await theirs()).length === 2);
  const last = (await does('read', ann)).at(-1);
  check(last.plaintext === `![GIF](${gifs[0].url}#gif&w=440&h=248)`, 'the GIF is sent, as today');
  check(Boolean(last.parent_message_id), 'as the answer that was set up');
  await app.key('Return');
  await until('what was typed', async () => (await theirs()).at(-1) === 'typed');
  check(true, 'what was typed is still there, and has the keyboard');
  await app.click('emoji');
  await app.place('first-emoji');
  check(!app.has('gifs'), 'it opens with emoji again');
  await app.picture(join(out, 'gifs-emoji.png'));
  await app.close();

  // ---- how it looks
  await fetch(`http://127.0.0.1:${GIFS}/api/config`);
  for (const theme of themes) {
    app = await open(theme);
    await app.click('emoji');
    await app.click('gifs-tab');
    await app.place('first-gif');
    if (theme === themes[0]) {
      const [left, top, width, height] = await app.place('first-gif');
      // Not the cursor in the box over them.
      const seen = async () => { await app.move([100, 60]); await wait(300); await app.picture(join(folder, 'now.png')); return execFileSync('convert', [join(folder, 'now.png'), '-crop', `620x200+0+${Math.round(top - 40)}`, 'rgb:-'], { maxBuffer: 1 << 28 }); };
      const before = await seen();
      // The one beside it.
      await app.click([left + width + 6 + width - 18, top + 18]);
      await wait(100);
      check(!before.equals(await seen()), 'one is a favourite at once');
      await until('its refusal', () => asked.includes('PUT gif-favorites/1 400'));
      check(before.equals(await seen()), 'and not any more if the server refuses');
      // The third is one too, under the first.
      await app.click([left + width - 18, top + height + 6 + 18]);
      await answered('PUT gif-favorites/2 204');
    }
    await beside(theme, 'liked');
    await app.click('favourites');
    await beside(theme, 'favourites');
    await app.close();
  }
  app = null;
  console.log('all good');
} catch (error) {
  await app?.picture(join(out, 'gifs-failed.png'));
  console.log(asked.slice(-8).join('\n'));
  throw error;
} finally {
  await app?.close();
  await browser.close();
  await close();
  server.close();
  server.closeAllConnections();
  rmSync(folder, { recursive: true, force: true });
}
