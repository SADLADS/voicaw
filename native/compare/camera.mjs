// Our own camera in a call, in the real program and beside today's app: its button, ourselves among the others, large and in a window
// of its own, and what's said when there's none.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins
//   node compare/camera.mjs <folder for pictures> [themes, or all]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { LONG, camera, climbers, joins } from './sharing.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-camera-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-camera-room-'));
const BAR = 32;
const HEIGHT = SIZE.height - BAR;
const SHOTS = ['trouble', 'on', 'large', 'away'];
// What every camera sees: red on its left and green on its right, so it shows which way round it is.
const drawing = ['-y', '-loglevel', 'error', '-f', 'lavfi', '-i', 'color=c=0xbb5522:s=640x720:r=10:d=1[l];color=c=0x008800:s=640x720:r=10:d=1,drawbox=x=400:y=80:w=120:h=120:color=white:t=fill[r];[l][r]hstack'];
const [film, kept, seen] = ['camera.y4m', 'kept.nv12', 'camera.nv12'].map((name) => join(folder, name));
execFileSync('ffmpeg', [...drawing, '-pix_fmt', 'yuv420p', film]);
execFileSync('ffmpeg', [...drawing, '-pix_fmt', 'nv12', '-frames:v', '1', '-f', 'rawvideo', kept]);

const today = await startToday([...fakeMicArgs(), `--use-file-for-fake-video-capture=${film}`]);
let room;
try {
  room = await quietRoom(folder);
  const { ann, ben, url } = await climbers(today.browser);
  await ben.page.click('button[aria-label="Start a group call"]:not([disabled])', LONG);
  await camera(ben);

  // ---- today's
  const { page } = ann;
  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
  await page.goto(url);
  // Our own screen isn't there yet, nor what guilds have on the rail.
  await page.addStyleTag({ content: '.screen-share-toggle, .rail-separator, .nav-item:has(.rail-add) { display: none !important; }' });
  await joins(ann);
  const drawn = async (what) => {
    await page.mouse.move(600, HEIGHT - 110);
    for (const theme of themes) {
      await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
      await rest(300);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
    }
  };
  const plays = (what, count = 1) => page.waitForFunction(([what, count]) => [...document.querySelectorAll(what)].filter((it) => it.videoWidth > 0).length === count, [what, count], LONG);
  await plays('.call-panel-video video');
  await page.evaluate(() => {
    const { mediaDevices } = navigator;
    window.asks = mediaDevices.getUserMedia.bind(mediaDevices);
    mediaDevices.getUserMedia = async () => { throw new DOMException('none', 'NotFoundError'); };
  });
  await page.click('.call-panel button[aria-label="Turn on camera"]');
  await page.waitForSelector('.call-panel .voice-view-error');
  await drawn('trouble');
  await page.evaluate(() => { navigator.mediaDevices.getUserMedia = window.asks; });
  await page.click('.call-panel button[aria-label="Turn on camera"]');
  await plays('.call-panel-video video', 2);
  await drawn('on');
  await page.click('.call-panel-video:has(video[aria-label="Your camera"])');
  await plays('.stream-view video');
  await drawn('large');
  const [popup] = await Promise.all([page.waitForEvent('popup'), page.click('.stream-button[aria-label="Pop out"]')]);
  await popup.waitForFunction(() => document.querySelector('video')?.videoWidth > 0, null, LONG);
  await drawn('away');
  await page.context().close();

  // ---- this one's
  const display = process.env.DRIVE_DISPLAY ?? ':94';
  await used(out, { display, theme: themes[0], env: { ...room.env, VOICAW_DRIVE_CAMERA: seen } }, async (app, { mine, start }) => {
    const env = { ...process.env, DISPLAY: display };
    const shot = async (what, theme) => { await app.move([600, SIZE.height - 110]); await rest(300); await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true }); };
    const colour = (x, y) => [...execFileSync('import', ['-window', 'root', '-crop', `1x1+${Math.round(x)}+${Math.round(y)}`, '-depth', '8', 'rgb:-'], { env })];
    const isLike = ([r, g, b], [x, y, z]) => Math.abs(r - x) + Math.abs(g - y) + Math.abs(b - z) < 60;
    const [RED, GREEN] = [[0xbb, 0x55, 0x22], [0, 0x88, 0]];
    /** Which is on its left, and on its right. */
    const shows = async (what, [left, right], says) => { await until(says, async () => { const [x, y, width, height] = await app.place(what); return isLike(colour(x + width * 0.2, y + height * 0.5), left) && isLike(colour(x + width * 0.8, y + height * 0.6), right); }, 12000); ok(says); };
    const isThere = (title) => { try { execFileSync('xwininfo', ['-name', title], { env, stdio: 'ignore' }); return true; } catch { return false; } };
    const OURS = 'Your camera – Voicaw';
    /** What ben sees of us, on the left and on the right. */
    const seenOfUs = () => ben.page.evaluate((name) => {
      const video = document.querySelector(`.call-panel-video video[aria-label="${name}'s camera"]`);
      if (!video?.videoWidth) return null;
      const canvas = Object.assign(document.createElement('canvas'), { width: 100, height: 100 });
      const pen = canvas.getContext('2d');
      pen.drawImage(video, 0, 0, 100, 100);
      return [20, 80].map((x) => [...pen.getImageData(x, 60, 1, 1).data].slice(0, 3));
    }, ann.name);
    const benSees = async (says) => { await until(says, async () => { const both = await seenOfUs(); return both && isLike(both[0], RED) && isLike(both[1], GREEN); }, 15000); ok(says); };
    const benSeesNothing = async (says) => { await until(says, async () => await seenOfUs() === null, 15000); ok(says); };

    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const his = `other-seen ${ben.name}`;
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      rmSync(seen, { force: true });
      await app.click('row Climbers');
      await app.click('join-call');
      await app.place(his);
      await app.click('call-camera');
      await app.place('camera-trouble');
      await app.place('bar-camera-trouble');
      await shot('trouble', theme);
      copyFileSync(kept, seen);
      await app.click('call-camera');
      await app.gone('camera-trouble');
      await app.place('ourselves-seen');
      await rest(500);
      await shot('on', theme);
      await app.click('ourselves-seen');
      await app.place('stage-camera');
      await rest(500);
      await shot('large', theme);
      await app.move('stage-camera');
      await app.click('stage-out');
      await app.place('bring-back');
      await app.place('other stage-camera');
      await app.front();
      await rest(300);
      await shot('away', theme);
      await app.click('bring-back');
      await app.place('stage-camera');
      await app.key('Escape');
      await app.gone('stage-camera');
      if (theme !== themes.at(-1)) { await app.click('call-hang-up'); await app.place('join-call'); }
    }

    // ---- ourselves, and what they see
    await shows('ourselves-seen', [GREEN, RED], "it's as in a mirror");
    await benSees('and the others see it as it is');
    await app.click('ourselves-seen', 3);
    await rest(300);
    await app.click('ourselves-seen');
    await app.place('stage-camera');
    ok('nobody sets how loud they are themselves: a right click does nothing, and a click makes it large');
    await shows('stage', [GREEN, RED], 'large, also as in a mirror');
    await app.move('stage-camera');
    await app.place('stage-bar');
    check(!app.has('stage-mute') && !app.has('stage-quality') && app.has('stage-full'), 'its bar has nothing for a sound, nor for how much of it comes');
    await app.key('Right');
    await app.place('ourselves-seen');
    await app.gone(his);
    await app.key('Left');
    await app.place(his);
    ok('the arrows go to the others and back');
    await app.click('row Notes');
    await app.gone('stage-camera');
    await rest(600);
    check(!app.has('corner'), "it doesn't come along in the corner");
    await app.click('row Climbers');
    await app.move('stage-camera');
    await app.doubleClick('stage-camera');
    await until('all of the window', async () => (await app.place('stage'))[2] === SIZE.width);
    await app.key('Escape');
    await until('its place', async () => (await app.place('stage'))[2] < SIZE.width);
    ok('two clicks: all of the screen, and back');
    await app.move('stage-camera');
    await app.click('stage-out');
    await until('its name', () => isThere(OURS));
    ok('in its own window, it says whose it is');
    await app.front();
    await app.click('camera');
    await until('its window to close', () => !isThere(OURS));
    await app.gone('bring-back');
    ok('turned off under the list, its window goes too');
    await app.place('ourselves');
    await benSeesNothing('and nobody sees it');

    // ---- what goes wrong
    await app.click('camera');
    await benSees('on again');
    rmSync(seen);
    await app.place('bar-camera-trouble');
    ok("unplugged, and there's no other: it says so");
    await app.place('ourselves');
    await benSeesNothing("and it's off");
    await app.click('dismiss-camera-trouble');
    await app.gone('bar-camera-trouble');
    await app.gone('camera-trouble');
    ok("which goes once it's read");
    copyFileSync(kept, seen);
    await rest(600);
    check(!app.has('ourselves-seen'), "it doesn't come back by itself");
    await app.click('call-camera');
    await benSees('but with its button');

    // ---- another call
    await app.click('call-hang-up');
    await ben.page.waitForFunction((name) => !document.querySelector('.call-panel').textContent.includes(name), ann.name, LONG);
    await rest(300);
    await app.click('join-call');
    await app.place(his);
    await rest(1500);
    check(app.has('ourselves') && await seenOfUs() === null, "joined again, it's off");
    await app.click('call-hang-up');
    await ben.page.click('.call-panel button[aria-label="Leave call"]');
    await ben.page.goto(`${WEB}/dm/${ann.id}`);
    await ben.page.click(`button[aria-label="Call ${ann.name}"]`, LONG);
    await app.click('accept');
    await camera(ben);
    await app.click('call-camera');
    await app.place('other-seen');
    await shows('ourselves-seen', [GREEN, RED], 'with one other');
    const [ours, theirs] = [await app.place('ourselves-seen'), await app.place('other-seen')];
    check(ours[0] < theirs[0] && ours[2] === theirs[2], "we're on the left, as large as they are");
    await benSees('and they see us');
    await app.picture(join(out, 'direct-native.png'), { moves: true });
  });
  for (const what of SHOTS) {
    for (const theme of themes) {
      const [native, todays] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
      const cut = join(out, `${what}-${theme}-native-page.png`);
      execFileSync('convert', [native, '-crop', `${SIZE.width}x${HEIGHT}+0+${BAR}`, '+repage', cut]);
      console.log(`${what} ${theme}: ${sideBySide(cut, todays, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
    }
  }
} finally {
  await today.close();
  await room?.close();
  rmSync(folder, { recursive: true, force: true });
}
