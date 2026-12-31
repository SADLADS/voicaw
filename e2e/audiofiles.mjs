// Sounds sent as files (docs/uploads.md, Audio files): a WAV, MP3, OGG, Opus, M4A, AAC and FLAC
// (made with ffmpeg) each get the player and play for the other side, with nothing downloaded
// before Play; seeking; one at a time; a WMA and a broken WAV are files to download; without a
// service worker it's downloaded whole; file boxes and players are on a line of their own; a
// webhook's sound; every theme; a phone.
//   node e2e/serve.mjs &   then   node e2e/audiofiles.mjs [screenshot dir]   (needs ffmpeg)
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome, signUp, openChat, makeFriends, copyLogin, devices, BASE } from './helpers.mjs';

const dir = process.argv[2];
if (dir) mkdirSync(dir, { recursive: true });
const shot = (page, name) => (dir ? page.screenshot({ path: `${dir}/${name}.png` }) : null);
const check = (ok, what) => {
  if (!ok) throw new Error(what);
  console.log(`  ok: ${what}`);
};

const work = mkdtempSync(join(tmpdir(), 'voicaw-e2e-audio-'));
const sound = (name, codec) => {
  const path = join(work, name);
  execFileSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'sine=frequency=330:duration=20', '-ar', '48000', ...codec, path]);
  return readFileSync(path);
};
// Types as systems name them; '' and octet-stream are told by the name.
const FILES = [
  ['tone.wav', 'audio/x-wav', ['-c:a', 'pcm_s16le']],
  ['tone.mp3', 'audio/mpeg', ['-c:a', 'libmp3lame']],
  ['tone.ogg', 'audio/ogg', ['-c:a', 'libvorbis']],
  ['tone.opus', 'application/octet-stream', ['-c:a', 'libopus']],
  ['tone.m4a', 'audio/x-m4a', ['-c:a', 'aac']],
  ['tone.aac', 'audio/aac', ['-c:a', 'aac']],
  ['tone.flac', 'application/octet-stream', ['-c:a', 'flac']],
].map(([name, mimeType, codec]) => ({ name, mimeType, buffer: sound(name, codec) }));

async function attach(page, files, before = '', after = '') {
  await page.click('#dm-input');
  if (before) await page.keyboard.type(before);
  const [chooser] = await Promise.all([
    page.waitForEvent('filechooser'),
    page.click('.attach-button').then(() => page.click('text=Upload a file')),
  ]);
  await chooser.setFiles(files);
  await page.waitForTimeout(500);
  if (after) await page.keyboard.type(after);
  await page.keyboard.press('Enter');
}
const api = (page, method, path, body) => page.evaluate(async ([m, p, b]) => {
  const res = await fetch(`/api${p}`, {
    method: m,
    headers: { 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid, 'Content-Type': 'application/json' },
    body: b ? JSON.stringify(b) : undefined,
  });
  if (!res.ok) throw new Error(`${m} ${p}: ${res.status}`);
  return res.json();
}, [method, path, body]);

const player = (page, name) => page.locator('.audio-player', { has: page.locator(`.audio-player-name:text-is("${name}")`) }).last();
const now = (row) => row.locator('audio').evaluate((a) => ({ time: a.currentTime, paused: a.paused, duration: a.duration, src: a.currentSrc }));
async function plays(row) {
  await row.locator('.audio-player-play').click();
  for (let i = 0; i < 100; i++) {
    const at = await now(row);
    if (!at.paused && at.time > 0.3) return at;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`didn't play: ${JSON.stringify(await now(row))}`);
}
// Nothing beside `selector`'s boxes: the text before ends above, the text after starts below,
// with no empty line between.
const lines = (page, before, selector) => page.locator('.each-dm-message-wrapper', { hasText: before }).last().evaluate((row, sel) => {
  const boxes = [...row.querySelectorAll(sel)].map((el) => el.getBoundingClientRect());
  const texts = [];
  const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const text = walker.currentNode;
    if (!/^\s*(above|below)/.test(text.data)) continue;
    const range = document.createRange();
    range.selectNodeContents(text);
    texts.push([...range.getClientRects()].find((r) => r.width > 5));
  }
  return { boxes: boxes.map((b) => [b.top, b.bottom]), texts: texts.map((r) => [r.top, r.bottom]) };
}, selector);

const browser = await launchChrome({ args: ['--autoplay-policy=no-user-gesture-required'] });
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob');
  await makeFriends(alice, bob);
  await openChat(alice.page, bob.id);
  await openChat(bob.page, alice.id);
  await bob.page.waitForFunction(() => !!navigator.serviceWorker?.controller, null, { timeout: 20000 });
  const b = bob.page;

  console.log('every format');
  await attach(alice.page, FILES);
  await player(b, 'tone.flac').waitFor({ timeout: 30000 });
  check(await b.locator('.audio-player').count() === FILES.length, 'a player for each');
  check((await player(b, 'tone.wav').locator('.audio-player-time').textContent()) === '0:00 / 0:20', 'its length shown before playing');
  check(await b.evaluate(() => [...document.querySelectorAll('.audio-player audio')].every((a) => !a.getAttribute('src'))), 'nothing loaded before Play');
  await shot(b, '1-players');
  for (const { name } of FILES) {
    const at = await plays(player(b, name));
    check(at.src.includes('/__voicaw-media/') && Math.abs(at.duration - 20) < 1, `${name} plays, streamed (${at.duration.toFixed(1)} s)`);
  }
  check(await b.evaluate(() => [...document.querySelectorAll('.audio-player audio')].filter((a) => !a.paused).length) === 1, 'only the last one still playing');

  const wav = player(b, 'tone.wav');
  await wav.locator('.audio-player-seek').click(); // its middle, scrolled into view
  await b.waitForTimeout(500);
  check(Math.abs((await now(wav)).time - 10) < 1.5, 'a click in the middle goes to the middle');
  check((await now(player(alice.page, 'tone.mp3'))).src.startsWith('blob:'), "the sender's own plays from the file at hand");
  await plays(player(alice.page, 'tone.mp3'));

  console.log('what a browser cannot play');
  await attach(alice.page, [
    { name: 'old.wma', mimeType: 'audio/x-ms-wma', buffer: Buffer.from('not really') },
    { name: 'broken.wav', mimeType: 'audio/wav', buffer: Buffer.alloc(5000, 7) },
  ]);
  await b.locator('.attachment-file:has-text("old.wma")').waitFor({ timeout: 15000 });
  check(true, 'a WMA is a file to download');
  await player(b, 'broken.wav').locator('.audio-player-play').click();
  await b.locator('.attachment-file:has-text("broken.wav")').waitFor({ timeout: 15000 });
  await alice.page.locator('.attachment-file:has-text("broken.wav")').waitFor({ timeout: 15000 });
  check(true, 'a broken WAV turns into one, for both sides');

  console.log('lines of their own');
  const zip = { name: 'stuff.zip', mimeType: 'application/zip', buffer: Buffer.alloc(900) };
  const zip2 = { ...zip, name: 'more.zip' };
  for (const [what, files, selector] of [['above files', [zip, zip2], '.attachment-file'], ['above sound', [FILES[0]], '.audio-player']]) {
    await attach(alice.page, files, `${what} `, ' below');
    await b.locator('.each-dm-message-wrapper', { hasText: what }).locator(selector).first().waitFor({ timeout: 15000 });
    await b.waitForTimeout(300);
    const { boxes, texts } = await lines(b, what, selector);
    console.log('   ', JSON.stringify({ boxes, texts }));
    const tops = [texts[0], ...boxes, texts[1]];
    check(texts.length === 2 && tops.every((r, i) => !i || (r[0] >= tops[i - 1][1] - 1 && r[0] - tops[i - 1][1] < 16)), `${what}: text, box, text, one under the other`);
  }
  // Written with line breaks around it.
  await alice.page.click('#dm-input');
  await alice.page.keyboard.type('above break');
  await alice.page.keyboard.press('Shift+Enter');
  await attach(alice.page, [zip], '', '');
  await b.locator('.each-dm-message-wrapper', { hasText: 'above break' }).locator('.attachment-file').waitFor({ timeout: 15000 });
  await b.waitForTimeout(300);
  await shot(b, '2-lines');

  console.log('themes');
  for (const theme of ['light', 'familiar', 'slack', 'halloween', 'christmas']) {
    await b.evaluate((th) => localStorage.setItem('theme', th), theme);
    await b.reload();
    await player(b, 'tone.wav').waitFor({ timeout: 20000 });
    await b.waitForTimeout(500);
    await shot(b, `3-${theme}`);
  }
  await b.evaluate(() => localStorage.setItem('theme', 'dark'));

  console.log('a phone without a service worker');
  const context = await browser.newContext({ ...devices['Pixel 7'], serviceWorkers: 'block' });
  const p = await context.newPage();
  await p.goto(BASE);
  await copyLogin(b, p);
  // A copied login has no keys, so it reads a guild, which isn't encrypted.
  const guild = await api(alice.page, 'POST', '/guilds', { name: 'Sounds' });
  const guildId = guild.id ?? guild.guild?.id;
  const invite = await api(alice.page, 'POST', `/guilds/${guildId}/invites`, {});
  await api(b, 'POST', `/invites/${invite.code}`);
  await alice.page.goto(`${BASE}/guild/${guildId}`);
  await alice.page.waitForSelector('#dm-input');
  await attach(alice.page, [FILES[0]], 'guild sound');
  await player(alice.page, 'tone.wav').waitFor();
  await p.goto(alice.page.url());
  await player(p, 'tone.wav').waitFor({ timeout: 20000 });
  check((await plays(player(p, 'tone.wav'))).src.startsWith('blob:'), 'in a guild: downloaded whole, plays');
  const fits = await player(p, 'tone.wav').evaluate((el) => el.getBoundingClientRect().right <= window.innerWidth && el.scrollWidth <= el.clientWidth);
  check(fits, 'fits the phone');
  await shot(p, '4-phone');

  console.log("a webhook's sound");
  const channelId = new URL(alice.page.url()).pathname.split('/').pop();
  const made = await api(alice.page, 'POST', `/channels/${channelId}/webhooks`, { name: 'Hook' });
  const hook = made.webhook ?? made;
  const form = new FormData();
  form.append('files[0]', new Blob([FILES[0].buffer], { type: 'audio/wav' }), 'hook.wav');
  const res = await fetch(`${BASE}/api/webhooks/${hook.id}/${hook.token}`, { method: 'POST', body: form });
  check(res.ok, `posted (${res.status})`);
  await player(alice.page, 'hook.wav').waitFor({ timeout: 15000 });
  await plays(player(alice.page, 'hook.wav'));
  check(true, 'the same player, and it plays');
  await shot(alice.page, '5-webhook');
  console.log('audiofiles: ok');
} catch (err) {
  console.error('audiofiles: FAILED', err.message.split('\n').slice(0, 3).join(' '));
  for (const [i, c] of browser.contexts().entries()) for (const pg of c.pages()) await shot(pg, `failed-${i}`)?.catch(() => {});
  process.exitCode = 1;
} finally {
  await browser.close();
  rmSync(work, { recursive: true, force: true });
}
