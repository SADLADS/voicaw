// A call's screen or camera while its chat isn't open, in the real program and beside today's app: in the corner, which it shares with
// videos, whoever's first, and in a window of its own.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins
//   node compare/elsewhere.mjs <folder for pictures> [themes, or all]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { LONG, camera, climbers, joins, shares, stops, watched } from './sharing.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-elsewhere-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs, openChat, send } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-elsewhere-room-'));
const BAR = 32;
const HEIGHT = SIZE.height - BAR;
const SHOTS = ['corner', 'camera', 'away'];
const film = join(folder, 'film.mp4');
execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'lavfi', '-i', 'testsrc=s=640x360:r=10:d=60', '-c:v', 'libx264', '-g', '10', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', film]);

const today = await startToday(fakeMicArgs());
let room;
try {
  room = await quietRoom(folder);
  const { ann, ben, cat, url } = await climbers(today.browser);
  await openChat(cat.page, ann.id);
  const [chooser] = await Promise.all([cat.page.waitForEvent('filechooser'), cat.page.click('.attach-button').then(() => cat.page.click('text=Upload a file'))]);
  await chooser.setFiles(film);
  await send(cat.page, 'The film');
  await cat.page.waitForFunction(() => /^\d+$/.test(document.querySelector('.video-player')?.closest('[data-msg-id]')?.dataset.msgId ?? ''));
  await cat.page.goto(url);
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
  // Our own aren't there yet, nor what guilds have on the rail.
  await page.addStyleTag({ content: '.voice-bar-actions, .voice-view-button:is([aria-label*="amera"], [aria-label*="creen"]), .rail-separator, .nav-item:has(.rail-add) { display: none !important; }' });
  await joins(ann);
  const drawn = async (what) => {
    for (const theme of themes) {
      await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
      await rest(300);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
    }
  };
  const small = (what) => page.waitForFunction((what) => document.querySelector(`${what} video`)?.videoWidth > 0, what, LONG);
  await page.click('.call-panel button:has-text("Watch Stream")');
  await small('.stream-view');
  await page.click('a[href="/dm/notes"]');
  await page.mouse.move(600, 200);
  await small('.stream-view.corner');
  await page.waitForSelector('.stream-watchers-button', LONG);
  await drawn('corner');
  await page.click('.stream-view.corner button[aria-label="Go to the call"]');
  await page.click('.call-panel-video');
  await small('.stream-view.camera');
  await page.click('a[href="/dm/notes"]');
  await page.mouse.move(600, 200);
  await small('.stream-view.camera.corner');
  await drawn('camera');
  await page.click('.stream-view.corner button[aria-label="Close"]');
  await page.click('.stream-view.corner button[aria-label="Go to the call"]');
  const [popup] = await Promise.all([page.waitForEvent('popup'), page.click('.stream-button[aria-label="Pop out"]')]);
  await popup.waitForFunction(() => document.querySelector('video')?.videoWidth > 0, null, LONG);
  await popup.screenshot({ path: join(out, 'window-today.png') });
  await page.mouse.move(600, 640);
  await drawn('away');
  await page.context().close();

  // ---- this one's
  const display = process.env.DRIVE_DISPLAY ?? ':94';
  await used(out, { display, theme: themes[0], env: room.env }, async (app, { mine, start }) => {
    const env = { ...process.env, DISPLAY: display };
    const shot = async (what, theme) => { await rest(300); await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true }); };
    const pixels = (x, y, width, height) => execFileSync('import', ['-window', 'root', '-crop', `${Math.round(width)}x${Math.round(height)}+${Math.round(x)}+${Math.round(y)}`, '-depth', '8', 'rgb:-'], { env, maxBuffer: 1 << 26 });
    const colour = (x, y) => [...pixels(x, y, 1, 1)];
    const isLike = ([r, g, b], [x, y, z]) => Math.abs(r - x) + Math.abs(g - y) + Math.abs(b - z) < 40;
    const [RED, GREEN] = [[0xbb, 0x55, 0x22], [0, 0x88, 0]];
    /** In its lower left part, over its bar. */
    const shows = async (what, which, says) => { await until(says, async () => { const [x, y, width, height] = await app.place(what); return isLike(colour(x + width * 0.2, y + height * 0.62), which); }, 12000); ok(says); };
    const isAt = async (x, y, says) => { await until(says, async () => { const [left, top] = await app.place('corner'); return Math.abs(left - x) < 1 && Math.abs(top - y) < 1; }); ok(says); };
    const [HIGH, FAR, LOW] = [BAR + 50 + 16, SIZE.width - 320 - 16, SIZE.height - 180 - 16];
    const grab = async () => { const [x, y] = await app.place('corner'); return [x + 60, y + 40]; };
    const isThere = (title) => { try { execFileSync('xwininfo', ['-name', title], { env, stdio: 'ignore' }); return true; } catch { return false; } };
    const SCREEN = `${ben.name}'s screen – Voicaw`;
    const CAMERA = `${ben.name}'s camera – Voicaw`;
    const isHeard = async (is, says) => { await until(says, async () => (await room.loudest(700) > 0.03) === is, 12000); ok(says); };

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
      await app.click(watch);
      await app.place('stage-screen');
      await app.click('row Notes');
      await app.place('corner');
      await app.place(`stage-watchers ${cat.name}`);
      await app.place('stage-screen');
      await app.move([600, 200 + BAR]);
      await shot('corner', theme);
      await app.click('stage-open');
      await app.gone('corner');
      await app.click(seen);
      await app.place('stage-camera');
      await app.click('row Notes');
      await app.place('corner');
      await app.place('stage-camera');
      await app.move([600, 200 + BAR]);
      await rest(500);
      await shot('camera', theme);
      await app.click('stage-close');
      await app.place('stage-screen');
      await app.click('stage-open');
      await app.gone('corner');
      await app.place('stage-screen');
      await app.click('stage-out');
      await app.place('bring-back');
      await app.place('other stage-screen');
      if (theme === themes[0]) {
        await rest(600);
        execFileSync('import', ['-window', SCREEN, join(out, 'window-native.png')], { env });
      }
      await app.front();
      await app.move([600, 640 + BAR]);
      await rest(300);
      await shot('away', theme);
      await app.click('bring-back');
      await app.place('stage-screen');
      if (theme !== themes.at(-1)) { await app.click('call-hang-up'); await app.place('join-call'); }
    }

    // Only what's shared is to be heard.
    for (const one of [ben, cat]) await one.page.click('.call-panel button[aria-label="Mute"]', LONG);

    // ---- in the corner
    await until('its window to close', () => !isThere(SCREEN));
    ok('brought back, its window is closed');
    await app.click('row Notes');
    await isAt(FAR, LOW, 'it goes on in the lower right corner of another page');
    await shows('stage', RED, 'in its colours');
    await isHeard(true, 'and is heard');
    await until('ben to see us watch', async () => (await watched(ben.page)).includes(ann.name));
    ok('and they still see that we watch');
    await app.drag(await grab(), [200, 300], 100);
    await isAt(16, HIGH, 'it is dragged into another corner');
    check(app.has('stage-screen'), 'without a click');
    await app.drag('stage-out', [900, 600], 100);
    await rest(300);
    await isAt(16, HIGH, 'but not by its buttons');
    await app.move('stage-mute');
    // It slides out.
    await rest(400);
    await app.click('stage-volume');
    await app.key('Home');
    await isHeard(false, "its slider's there too: silenced");
    await app.key('End');
    await isHeard(true, 'and loud again');
    await app.doubleClick(await grab());
    await until('all of the window', async () => (await app.place('stage'))[2] === SIZE.width);
    await app.key('Escape');
    await isAt(16, HIGH, 'two clicks: over all of the screen, and back into its corner');
    await app.drag(await grab(), [900, 600], 100);
    await isAt(FAR, LOW, 'and back');

    // ---- one at a time, whoever's first
    await app.click(`row ${cat.name}`);
    await rest(900);
    await app.click('film');
    await rest(900);
    await app.click('row Notes');
    await app.gone('film');
    await rest(600);
    check(app.has('stage-screen') && app.has('corner'), "a video that's left doesn't take its place");
    await app.click('stage-open');
    await app.gone('corner');
    await app.place('stage-screen');
    await app.click(`row ${cat.name}`);
    await app.place('corner');
    await app.click('stage-close');
    await app.gone('corner');
    await until('ben to see that', async () => !(await watched(ben.page)).includes(ann.name));
    ok("closed there, it's over, and they see that");
    await rest(700);
    await app.click('film');
    await rest(900);
    await app.click('row Notes');
    await app.place('corner');
    await app.place('film');
    ok('now the video has the corner');
    // It's higher than a screen, as it has its bar over it.
    const [, ITS] = await app.place('corner');
    await app.click('row Climbers');
    await rest(700);
    await isAt(FAR, ITS, 'also beside a call');
    await app.click(watch);
    await app.place('stage-screen');
    await isAt(FAR, HIGH, "it's in the upper one while the call shows a screen");
    await app.click('row Notes');
    await isAt(FAR, ITS, 'and comes down again');
    check(app.has('film') && !app.has('stage'), 'the screen waits');
    await isHeard(true, 'but is heard');
    await app.click('corner-close');
    await app.place('stage-screen');
    ok('and is there once the video is closed');

    // ---- in a window
    await app.click('stage-out');
    await app.gone('corner');
    await app.place('other stage-screen');
    await until('its name', () => isThere(SCREEN));
    await shows('other stage', RED, 'it has a window of its own');
    await app.front();
    await app.click('row Climbers');
    await app.place('bring-back');
    await app.click(seen);
    await until('its other name', () => isThere(CAMERA) && !isThere(SCREEN));
    await app.place('small-screen');
    await app.front(CAMERA);
    await shows('other stage', GREEN, 'which also has the camera that is made large');
    await app.click('other stage-close');
    await until('the screen in it', () => isThere(SCREEN));
    await shows('other stage', RED, 'and the screen again when that is closed');
    await app.closes(SCREEN);
    await app.place('stage-screen');
    check(!app.has('bring-back'), "closed: it's on the page again");
    await app.front();
    await app.click('stage-out');
    await app.place('other stage-back');
    await rest(500);
    await app.click('other stage-back');
    await app.place('stage-screen');
    ok('and so it is when it is brought back from there');
    await app.click('stage-out');
    await app.place('other stage-screen');
    await app.front();
    await app.click('row Notes');
    await rest(500);
    check(!app.has('corner') && app.has('other stage-screen'), "in its window it isn't in the corner too");
    await app.closes(SCREEN);
    await app.place('corner');
    ok('closed there: into the corner');
    await app.click('stage-out');
    await app.place('other stage-screen');
    await stops(ben);
    await until('its window to close', () => !isThere(SCREEN));
    await app.gone('corner');
    ok("they stop: it's gone, with its window");
    await shares(ben);
    await app.front();
    await app.click('row Climbers');
    await app.click(watch);
    await app.place('stage-screen');
    await app.click('stage-out');
    await app.place('other stage-screen');
    await app.front();
    await app.click('call-hang-up');
    await until('its window to close', () => !isThere(SCREEN));
    ok('and so it is when we hang up');
    const kept = JSON.parse(readFileSync(join(mine.home, 'voicaw/settings.json'), 'utf8'));
    check(kept.pip.corner === 'bottom-right', 'the corner is kept');
  });
  for (const theme of themes) {
    for (const what of SHOTS) {
      const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
      execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+${BAR}`, '+repage', native]);
      if (what !== 'away') for (const path of [native, theirs]) execFileSync('mogrify', ['-crop', `360x220+${SIZE.width - 360}+${HEIGHT - 220}`, '+repage', path]);
      console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
    }
  }
  console.log(`Look at the pictures: ${out}`);
} finally {
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
