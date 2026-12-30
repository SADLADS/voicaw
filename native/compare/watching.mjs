// Others' screens and cameras in a call, with the real program and two people in today's app in Chrome: how it looks beside today's,
// that a screen moves, is heard as loud as it's set, zoomed, over all of the screen, and that the others are told who watches.
// Needs cargo build -p voicaw-app --features drive
//   node compare/watching.mjs <folder for pictures> [themes, or all]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-watching-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs, makeFriends, openChat, signUp } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-watching-room-'));
const HEIGHT = SIZE.height - 32;
const SHOTS = ['offers', 'watched', 'watchers', 'quality', 'large'];
const LONG = { timeout: 20000 };
/** What's shared, instead of the screen: still but for a small part, and with a sound. */
const films = () => {
  navigator.mediaDevices.getDisplayMedia = async () => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 });
    const pen = canvas.getContext('2d');
    let at = 0;
    const draws = () => {
      pen.fillStyle = '#224466'; pen.fillRect(0, 0, 1280, 720);
      pen.fillStyle = '#bb5522'; pen.fillRect(0, 360, 640, 360);
      pen.fillStyle = '#fff'; pen.font = '60px sans-serif'; pen.fillText('What is shared', 80, 120);
      at += 1; pen.fillStyle = at % 2 ? '#fff' : '#000'; pen.fillRect(1220, 0, 60, 60);
    };
    draws();
    setInterval(draws, 200);
    const sound = new AudioContext();
    const [tone, loud, all] = [sound.createOscillator(), sound.createGain(), sound.createMediaStreamDestination()];
    loud.gain.value = 0.2;
    tone.connect(loud).connect(all);
    tone.start();
    return new MediaStream([...canvas.captureStream(15).getTracks(), ...all.stream.getTracks()]);
  };
};
const today = await startToday(fakeMicArgs());
let room;
let manager;
try {
  room = await quietRoom(folder);
  const [ann, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben, cat);
  await makeFriends(ben, cat);
  await ben.page.addInitScript(films);
  await ben.page.goto(`${WEB}/dm/friends`);
  await ben.page.click('button[aria-label="New group"]');
  await ben.page.fill('input[aria-label="Group name"]', 'Climbers');
  for (const other of [ann, cat]) await ben.page.check(`.user-picker-row:has-text("${other.name}") input`);
  await ben.page.click('button:has-text("Create Group")');
  await ben.page.waitForURL('**/dm/g/**');
  const url = ben.page.url();
  await cat.page.goto(url);
  const joins = async ({ page }) => { await page.click('.incoming-call button[aria-label="Accept"], .group-call-panel button:has-text("Join call")', LONG); await page.waitForSelector('.group-call-panel .voice-view-controls', LONG); };
  const shares = async ({ page }) => {
    await page.click('.call-panel button[aria-label="Share your screen"]', LONG);
    await page.click('.go-live-dialog button:has-text("Go Live")');
    await page.waitForSelector('.call-panel button[aria-label="Stop sharing your screen"]', LONG);
  };
  const camera = ({ page }) => page.click('.call-panel button[aria-label="Turn on camera"]', LONG);
  const stops = ({ page }) => page.click('.call-panel button[aria-label="Stop sharing your screen"]', LONG);
  const watched = (page) => page.evaluate(() => document.querySelector('.stream-view .stream-watchers-button')?.getAttribute('aria-label') ?? '');
  await ben.page.click('button[aria-label="Start a group call"]:not([disabled])', LONG);
  await joins(cat);
  await shares(ben);
  await camera(ben);
  await cat.page.click('.call-panel button:has-text("Watch Stream")', LONG);

  // ---- today's
  const { page } = ann;
  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
  await page.goto(url);
  // Our own aren't there yet, nor what's apart from the page, nor what guilds have on the rail.
  await page.addStyleTag({ content: '.voice-bar-actions, .voice-view-button:is([aria-label*="amera"], [aria-label*="creen"]), .stream-button[aria-label="Pop out"], .rail-separator, .nav-item:has(.rail-add) { display: none !important; }' });
  await joins(ann);
  await page.waitForFunction(() => document.querySelector('.call-panel-video video')?.videoWidth > 0, null, LONG);
  const drawn = async (what, first = async () => {}) => {
    for (const theme of themes) {
      await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
      await first();
      await rest(400);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
    }
  };
  const pokes = async () => { await page.mouse.move(600, 260); await page.mouse.move(601, 262); };
  await page.mouse.move(600, 640);
  await drawn('offers');
  await page.click('.call-panel button:has-text("Watch Stream")');
  await page.waitForFunction(() => document.querySelector('.stream-view video')?.videoWidth > 0, null, LONG);
  await page.waitForSelector('.stream-watchers-button', LONG);
  await drawn('watched', pokes);
  await page.click('.stream-watchers-button');
  await drawn('watchers', pokes);
  await page.click('button[aria-label="Stream quality"]');
  await drawn('quality', pokes);
  await page.keyboard.press('Escape');
  await page.click('.call-panel-video');
  await page.waitForFunction(() => document.querySelector('.stream-view.camera video')?.videoWidth > 0, null, LONG);
  await drawn('large', pokes);
  await page.context().close();

  // ---- this one's
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':94', theme: themes[0], env: room.env }, async (app, { mine, start }) => {
    const shot = async (what, theme) => { await rest(300); await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true }); };
    const wakes = async () => { await app.move([600, 292]); await app.move([601, 294]); };
    const plays = async (is, what) => { await until(what, async () => is(await room.loudest(700)), 12000); ok(what); };
    /** What's on the screen there. */
    const pixels = (x, y, width, height) => execFileSync('import', ['-window', 'root', '-crop', `${Math.round(width)}x${Math.round(height)}+${Math.round(x)}+${Math.round(y)}`, '-depth', '8', 'rgb:-'], { env: { ...process.env, DISPLAY: app.display }, maxBuffer: 1 << 26 });
    const changes = async (what, x, y, width, height) => { const first = pixels(x, y, width, height); await until(what, () => !pixels(x, y, width, height).equals(first), 5000); ok(what); };
    /** In red, green and blue. */
    const colour = async (x, y) => [...pixels(x, y, 1, 1)];
    const isLike = ([r, g, b], [x, y, z]) => Math.abs(r - x) + Math.abs(g - y) + Math.abs(b - z) < 40;
    const SHARED = { blue: [0x22, 0x44, 0x66], red: [0xbb, 0x55, 0x22] };
    /** How large the screen that's shared is in its place, and from where. */
    const lies = async () => { const [x, y, width, height] = await app.place('stage'); const wide = Math.min(width, height * 16 / 9); return { x: x + (width - wide) / 2, y, width: wide, height: wide * 9 / 16 }; };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const watch = `watch ${ben.name}`;
    const seen = `other-seen ${ben.name}`;
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      await app.click('row Climbers');
      await app.click('join-call');
      await until('to be in it', () => app.has('call-lasts'), 20000);
      await app.place(watch);
      await app.place(seen);
      await rest(1500);
      await app.move([600, 672]);
      await shot('offers', theme);
      await app.click(watch);
      await app.place('stage-screen');
      await app.place(`stage-watchers ${cat.name}`);
      await wakes();
      await shot('watched', theme);
      await app.click(`stage-watchers ${cat.name}`);
      await wakes();
      await shot('watchers', theme);
      await app.click('stage-quality');
      await app.place('stage-qualities');
      await wakes();
      await shot('quality', theme);
      await app.key('Escape');
      await app.gone('stage-qualities');
      await app.click(seen);
      await app.place('stage-camera');
      await app.place('small-screen');
      await wakes();
      await shot('large', theme);
      if (theme !== themes.at(-1)) { await app.click('call-hang-up'); await app.place('join-call'); }
    }

    // ---- a camera that's large, and the screen beside it
    await until('ben to see us watch', async () => (await watched(ben.page)).includes(ann.name));
    ok("the others are told that we watch, also while it's small");
    const [cameraX, cameraY] = await app.place('stage');
    await changes("somebody's camera moves", cameraX + 300, cameraY + 20, 200, 200);
    await camera(cat);
    await app.place(`other-seen ${cat.name}`);
    await app.key('Right');
    await app.place(`other-large ${cat.name}`);
    await app.key('Right');
    await app.place(`other-large ${ben.name}`);
    await app.key('Left');
    await app.place(`other-large ${cat.name}`);
    ok('the arrow keys go from one camera to the next, and round');
    await cat.page.click('.call-panel button[aria-label="Turn off camera"]', LONG);
    await app.place('stage-screen');
    ok("their camera's off: the screen is large again");
    await app.click(seen);
    await app.place('stage-camera');
    await app.key('Escape');
    await app.place('stage-screen');
    check(!app.has('small-screen'), 'Escape: everybody again, and the screen is large');
    // Or it would be the second of two.
    await rest(700);
    await app.click(seen);
    await app.place('stage-camera');
    // There's no room for the message box otherwise.
    await app.resize({ width: SIZE.width, height: SIZE.height + 180 });
    await rest(500);
    await app.click('message-box');
    await app.key('Escape');
    await rest(300);
    check(app.has('stage-camera'), "not while something's written");
    await app.resize(SIZE);
    await rest(500);
    await app.click('small-screen');
    await app.place('stage-screen');
    ok('a press on the small one brings it back');

    // ---- what's shared
    const { x, y, width, height } = await lies();
    await app.move([x + 10, y + 60]);
    await changes('what is shared moves', x + width - 14, y + 4, 8, 8);
    check(isLike(await colour(x + width * 0.25, y + height * 0.7), SHARED.red) && isLike(await colour(x + width * 0.7, y + height * 0.4), SHARED.blue), 'in its colours, and all of it');
    const speaks = await room.loudest(1500);
    check(speaks > 0.05, 'and it is heard');
    await ben.page.click('.call-panel button[aria-label="Mute"]');
    await cat.page.click('.call-panel button[aria-label="Mute"]');
    await rest(500);
    const loud = await room.loudest(700);
    await app.click('stage-mute');
    await plays((it) => it < 0.003, "silenced: it isn't");
    await app.click('stage-mute');
    await plays((it) => Math.abs(it - loud) < loud * 0.2, 'and as loud again');
    await app.click('stage-volume');
    await app.key('Home');
    await plays((it) => it < 0.003, 'its slider goes down to nothing');
    await app.key('End');
    await plays((it) => it > loud * 1.5, 'and up to twice as loud');
    const kept = JSON.parse(readFileSync(join(mine.home, 'voicaw/settings.json'), 'utf8'));
    check(JSON.stringify(kept.stream_volumes).includes(`"${ben.id}":2`) && !JSON.stringify(kept.volumes).includes(`"${ben.id}"`), "that's the screen's own, and kept");
    await app.click('deafen');
    await plays((it) => it < 0.003, 'deafened: nothing is heard');
    await app.click('deafen');

    // ---- zoomed
    const at = [x + width * 0.25, y + height * 0.7];
    await app.move(at);
    await app.wheel(at, -2);
    await app.place('stage-whole');
    await rest(300);
    check(isLike(await colour(...at), SHARED.red), "zoomed with the wheel: what's under the pointer stays");
    await app.picture(join(out, 'zoomed.png'), { moves: true });
    const edge = [x + width * 0.7, y + height * 0.2];
    check(isLike(await colour(...edge), SHARED.blue), 'and the rest around it');
    await app.drag(at, [at[0] + 300, at[1] - 140]);
    await rest(200);
    await app.click('stage-whole');
    await app.gone('stage-whole');
    await rest(300);
    check(isLike(await colour(x + width * 0.7, y + height * 0.4), SHARED.blue), 'its percentage shows all of it again');
    await app.click('stage-larger');
    await app.place('stage-whole');
    await app.click('stage-scale');
    await app.key('End');
    await rest(300);
    await app.picture(join(out, 'most.png'), { moves: true });
    await app.key('Home');
    await app.gone('stage-whole');
    ok('and so do its buttons and its slider');

    // ---- how much of it comes
    const comes = () => ben.page.evaluate(() => document.querySelector('.stream-view video')?.videoWidth);
    check(await comes() > 0, 'ben sees their own');
    await app.click('stage-quality');
    await app.click('stage-low');
    await app.gone('stage-qualities');
    await app.click('stage-quality');
    await app.place('stage-qualities');
    await rest(4000);
    await app.picture(join(out, 'low.png'), { moves: true });
    await app.click('stage-auto');

    // ---- its bar goes, and all of the screen
    await app.move([x + 10, y + 60]);
    await app.move([600, 680]);
    await app.click('message-box');
    await app.gone('stage-bar');
    ok('its bar goes after a while');
    const env = { ...process.env, DISPLAY: app.display };
    manager = spawn('python3', [fileURLToPath(new URL('manager.py', import.meta.url))], { env, stdio: ['ignore', 'pipe', 'inherit'] });
    const said = [];
    const lines = createInterface({ input: manager.stdout });
    lines.on('line', (line) => said.push(line));
    await once(lines, 'line');
    const isFull = async () => { await until('the whole screen', () => said.at(-1) === 'full'); await until('it to be as large', async () => { const [left, top, across, down] = await app.place('stage'); return !left && !top && across === SIZE.width && down === SIZE.height + 200; }); };
    const isBack = async () => { await until('the window', () => said.at(-1) === 'back'); await app.place('title-bar'); await until('it on its page', async () => { const [, top,, high] = await app.place('stage'); return top > 32 && high < HEIGHT * 0.4 + 1; }); await rest(200); };
    await app.move([x + 20, y + 60]);
    await app.click('stage-full');
    await isFull();
    await app.move([500, 400]);
    await rest(300);
    execFileSync('import', ['-window', 'root', join(out, 'full.png')], { env });
    await app.gone('stage-bar');
    await app.hidden();
    ok('all of the screen: its bar goes there too, and the pointer');
    await app.key('Escape');
    await isBack();
    await app.doubleClick([x + 200, y + 60]);
    await isFull();
    await app.doubleClick([500, 400]);
    await isBack();
    ok('and with two clicks, there and back');
    await app.doubleClick(seen);
    await isFull();
    await app.place('stage-camera');
    ok("two clicks on somebody's camera: that's all of the screen");
    await app.key('Escape');
    await isBack();
    await app.click('stage-close');
    await app.place('stage-screen');
    await app.click('stage-full');
    await isFull();
    await stops(ben);
    await until('the window', () => said.at(-1) === 'back');
    await app.gone('stage');
    check(app.has('title-bar') && !app.has(watch), "they stop: it's gone, and so is all of the screen");

    // ---- in a call with one person it opens by itself
    await app.click('call-hang-up');
    for (const one of [ben, cat]) await one.page.click('.group-call-panel button[aria-label="Leave call"]', LONG);
    await openChat(ben.page, ann.id);
    await ben.page.click(`button[aria-label="Call ${ann.name}"]:not([disabled])`, LONG);
    await app.click('accept');
    await until('to be in it', () => app.has('call-lasts'), 20000);
    await shares(ben);
    await app.place('stage-screen');
    ok('with somebody: their screen opens by itself');
    await until('ben to see us watch', async () => (await watched(ben.page)).includes(ann.name));
    await app.move([600, 300]);
    await app.click('stage-close');
    await app.place(watch);
    check(!app.has('stage'), "closed: it's offered");
    await until('ben to see that', async () => !(await watched(ben.page)).includes(ann.name));
    ok("and they're told");
    await rest(1000);
    check(!app.has('stage'), "and it doesn't open again");
    await stops(ben);
    await app.gone(watch);
    await shares(ben);
    await app.place('stage-screen');
    ok('until they share again');
    await camera(ben);
    await app.place('other-seen');
    await app.picture(join(out, 'two.png'), { moves: true });
    await app.click('call-hang-up');
    await app.gone('stage');
  });
  for (const theme of themes) {
    for (const what of SHOTS) {
      const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
      execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+32`, '+repage', native]);
      console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
    }
  }
  console.log(`Look at the pictures: ${out}`);
} finally {
  if (manager?.exitCode === null) manager.kill();
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
