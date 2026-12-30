// Our own screen or a window in a call, in the real program and beside today's app: its button, what there is to choose from, how it's
// sent, what's heard with it, ourselves as live, and its end. Windows and the screen are those of the X server that the program is on.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins
//   node compare/screen.mjs <folder for pictures> [themes, or all]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { level, quietRoom } from './room.mjs';
import { LONG, camera, climbers, joins } from './sharing.mjs';
import { startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-screen-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-screen-room-'));
const BAR = 32;
const HEIGHT = SIZE.height - BAR;
const SHOTS = ['windows', 'chosen', 'live', 'away', 'small', 'asks', 'trouble'];
/** Without the window's bar today. */
const IN_BROWSER = ['asks', 'trouble'];
const NAME = 'What is shared';
const [WIDE, HIGH] = [320, 180];
/** A window that's red on its left and green on its right. */
const WINDOW = `
import sys, tkinter
it = tkinter.Tk()
it.title(sys.argv[1]); it.geometry(sys.argv[2])
for colour, side in (("#bb5522", "left"), ("#008800", "right")):
    tkinter.Frame(it, bg=colour, width=${WIDE / 2}, height=${HIGH}).pack(side=side)
it.mainloop()
`;
const opened = new Set();
const opens = (display, name, at) => {
  const it = spawn('python3', ['-c', WINDOW, name, `${WIDE}x${HIGH}${at}`], { env: { ...process.env, DISPLAY: display }, stdio: 'ignore' });
  opened.add(it);
  return async () => { if (opened.delete(it) && it.exitCode === null) { it.kill(); await once(it, 'exit'); } };
};
const thumbnail = join(folder, 'thumbnail.png');
execFileSync('convert', ['-size', `${WIDE / 2}x${HIGH}`, 'xc:#bb5522', 'xc:#008800', '+append', thumbnail]);

/** When ann left the call. */
const left = [];
const today = await startToday(fakeMicArgs());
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
  const enters = async () => {
    await page.goto(url);
    // What guilds have on the rail isn't there yet.
    await page.addStyleTag({ content: '.rail-separator, .nav-item:has(.rail-add) { display: none !important; }' });
    await joins(ann);
    await page.waitForFunction(() => document.querySelector('.call-panel-video video')?.videoWidth > 0, null, LONG);
  };
  const drawn = async (what, first = () => page.mouse.move(600, page.viewportSize().height - 110)) => {
    for (const theme of themes) {
      await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
      await first();
      await rest(300);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
    }
  };
  const share = '.call-panel button[aria-label="Share your screen"]';
  await enters();
  await page.click(share);
  await page.waitForSelector('.go-live-dialog');
  // It's the desktop that asks, not a browser, and today's desktop app has sound to share.
  await page.evaluate(() => { const words = document.querySelector('.go-live-dialog p.vc-hint'); words.textContent = words.textContent.replace('Your browser', 'Your desktop');
    const sound = Object.assign(document.createElement('label'), { className: 'screen-picker-sound me-auto', innerHTML: '<input type="checkbox" checked><span>Share sound</span>' });
    [...document.querySelectorAll('.go-live-dialog button')].find((it) => it.textContent === 'Cancel').before(sound);
  });
  await drawn('asks');
  await page.evaluate(() => { navigator.mediaDevices.getDisplayMedia = async () => { throw new DOMException('no', 'NotReadableError'); }; });
  await page.click('.go-live-dialog button:has-text("Go Live")');
  await page.waitForSelector('.call-panel .voice-view-error');
  await drawn('trouble');
  await page.click('.call-panel button[aria-label="Leave call"]');
  left.push(Date.now());
  // What the desktop app gives the page.
  await page.addInitScript(([name, thumbnail, wide, high]) => {
    const given = {
      platform: 'linux',
      getScreenSources: async () => ({ canShareSound: true, soundFrom: null, games: [], sources: [{ id: 'screen:1', name: 'Entire screen', kind: 'screen', thumbnail: null, icon: null }, { id: 'window:1', name, kind: 'window', thumbnail, icon: null }] }),
      chooseScreenSource: async () => true,
    };
    window.voicawDesktop = new Proxy(given, { get: (it, what) => (what in it ? it[what] : typeof what === 'string' && what.startsWith('on') ? () => () => {} : async () => null) });
    navigator.mediaDevices.getDisplayMedia = async () => {
      const canvas = Object.assign(document.createElement('canvas'), { width: wide, height: high });
      const pen = canvas.getContext('2d');
      const draws = () => { pen.fillStyle = '#bb5522'; pen.fillRect(0, 0, wide / 2, high); pen.fillStyle = '#008800'; pen.fillRect(wide / 2, 0, wide / 2, high); };
      draws();
      setInterval(draws, 100);
      return canvas.captureStream(15);
    };
  }, [NAME, `data:image/png;base64,${readFileSync(thumbnail).toString('base64')}`, WIDE, HIGH]);
  // It draws the window's bar itself then.
  await page.setViewportSize(SIZE);
  await enters();
  await page.click(share);
  await page.click('.screen-picker .settings-tab:has-text("Windows")');
  await page.waitForSelector('.screen-picker-source');
  await drawn('windows');
  await page.click('.screen-picker-source');
  await page.click('.stream-quality-option:has-text("720p")');
  await page.click('.stream-quality-option:has-text("30 fps")');
  await drawn('chosen');
  await page.click('.screen-picker button:has-text("Go Live")');
  const plays = (what) => page.waitForFunction((what) => document.querySelector(what)?.videoWidth > 0, what, LONG);
  await plays('.stream-view video');
  const pokes = async () => { await page.mouse.move(600, 292); await page.mouse.move(601, 294); };
  await drawn('live', pokes);
  await page.click('.call-panel-video');
  await plays('.stream-view.camera video');
  await drawn('small', pokes);
  await page.keyboard.press('Escape');
  await plays('.stream-view:not(.camera) video');
  await pokes();
  const [popup] = await Promise.all([page.waitForEvent('popup'), page.click('.stream-button[aria-label="Pop out"]')]);
  await popup.waitForFunction(() => document.querySelector('video')?.videoWidth > 0, null, LONG);
  await drawn('away');
  await page.context().close();
  left.push(Date.now());
  await ben.page.waitForFunction((name) => !document.querySelector('.call-panel').textContent.includes(name), ann.name, LONG);

  // ---- this one's
  const display = process.env.DRIVE_DISPLAY ?? ':94';
  const OURS = 'Your stream – Voicaw';
  const his = `other-seen ${ben.name}`;
  let limit = null;
  /** The server lets nobody send more than that, once it's said. */
  const change = (path, said) => { if (limit && 'streamLimit' in said) said.streamLimit = limit; };
  const env = { ...process.env, DISPLAY: display };
  const colour = (x, y) => [...execFileSync('import', ['-window', 'root', '-crop', `1x1+${Math.round(x)}+${Math.round(y)}`, '-depth', '8', 'rgb:-'], { env })];
  const isLike = ([r, g, b], [x, y, z]) => Math.abs(r - x) + Math.abs(g - y) + Math.abs(b - z) < 60;
  const [RED, GREEN] = [[0xbb, 0x55, 0x22], [0, 0x88, 0]];
  const isThere = (title) => { try { execFileSync('xwininfo', ['-name', title], { env, stdio: 'ignore' }); return true; } catch { return false; } };
  const logsIn = async (app) => {
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
  };
  const shots = (app) => async (what, theme, at = [600, SIZE.height - 110]) => { await app.move(at); await app.move([at[0] + 1, at[1] + 2]); await rest(300); await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true }); };
  const hangsUp = async (app) => { await app.click('call-hang-up'); left.push(Date.now()); await app.place('join-call'); };
  // Ten seconds after somebody left, the server takes them out if they aren't back: not just while they come in.
  const isChecked = () => left.some((at) => Date.now() - at > 8500 && Date.now() - at < 11000);
  const comesIn = async (app) => { await until('a good moment', () => !isChecked(), 30000); await app.click('row Climbers'); await app.click('join-call'); await app.place(his); await app.place('call-screen'); };

  // Where the desktop asks. There's none here, so that fails.
  await used(out, { display, theme: themes[0], env: { ...room.env, VOICAW_DRIVE_ASKS: '1' } }, async (app, { mine, start }) => {
    await logsIn(app);
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      const shot = shots(app);
      await comesIn(app);
      await rest(500);
      await app.click('call-screen');
      await app.place('go-live');
      check(!app.has('tab-windows'), `${theme}: where the desktop asks, only how it's sent`);
      await shot('asks', theme);
      await app.click('go-live');
      await app.place('screen-trouble');
      await app.place('bar-screen-trouble');
      await shot('trouble', theme);
      await app.click('dismiss-screen-trouble');
      await app.gone('screen-trouble');
      await app.gone('bar-screen-trouble');
      ok("it can't: it says so, until that's read");
      await hangsUp(app);
    }
  });

  await used(out, { display, change, theme: themes[0], env: room.env }, async (app, { mine, start }) => {
    let closes = opens(display, NAME, '+100+760');
    const source = `source ${NAME}`;
    await logsIn(app);
    /** What ben sees of ours: its left, its right and its size. */
    const seenOfUs = () => ben.page.evaluate(() => {
      const video = document.querySelector('.stream-view:not(.camera) video');
      if (!video?.videoWidth) return null;
      const canvas = Object.assign(document.createElement('canvas'), { width: 100, height: 100 });
      const pen = canvas.getContext('2d');
      pen.drawImage(video, 0, 0, 100, 100);
      return { size: [video.videoWidth, video.videoHeight], sides: [20, 80].map((x) => [...pen.getImageData(x, 60, 1, 1).data].slice(0, 3)) };
    });
    const benWatches = async (says) => {
      await ben.page.click('.call-panel button:has-text("Watch Stream")', LONG);
      const seen = await until(says, async () => { const seen = await seenOfUs(); return seen && isLike(seen.sides[0], RED) && isLike(seen.sides[1], GREEN) && seen; }, 15000);
      ok(says);
      return seen;
    };
    const benSeesNothing = async (says) => { await ben.page.waitForFunction((name) => !document.querySelector('.stream-view:not(.camera)') && !document.querySelector('.call-panel').textContent.includes(`${name} is sharing`), ann.name, LONG); ok(says); };
    const picks = async () => { await app.click('call-screen'); await app.place('source Entire screen'); await rest(400); await app.click('tab-windows'); await app.place(source); };
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); closes = opens(display, NAME, '+100+760'); await until('the window', () => isThere(NAME)); }
      const shot = shots(app);
      await comesIn(app);
      await app.click('call-screen');
      await app.place('source Entire screen');
      await rest(400);
      if (theme === themes[0]) await app.picture(join(out, 'screens-native.png'), { moves: true });
      await app.click('tab-windows');
      await app.place(source);
      await shot('windows', theme);
      await app.click(source);
      await app.click('height-720');
      await app.click('rate-30');
      await shot('chosen', theme);
      await app.click('go-live');
      await app.gone('go-live');
      await app.place('stage-screen');
      await app.place('bar-sharing');
      await rest(500);
      await shot('live', theme, [600, 292]);
      await app.click(his);
      await app.place('stage-camera');
      await app.place('small-screen');
      await rest(300);
      await shot('small', theme, [600, 292]);
      await app.key('Escape');
      await app.place('stage-screen');
      await app.move([600, 292]);
      await app.click('stage-out');
      await app.place('bring-back');
      await app.place('other stage-screen');
      await until('its name', () => isThere(OURS));
      await app.front();
      await rest(300);
      await shot('away', theme);
      await app.click('bring-back');
      await app.place('stage-screen');
      if (theme !== themes.at(-1)) await hangsUp(app);
    }

    // ---- what's seen of it
    const [x, y, width, height] = await app.place('stage');
    const middle = x + width / 2;
    await until('its colours', () => isLike(colour(middle - 60, y + height / 2), RED) && isLike(colour(middle + 60, y + height / 2), GREEN));
    ok('we see it as it is, not as in a mirror');
    const { size } = await benWatches('and so does ben');
    check(size[0] === WIDE && size[1] === HIGH, "as large as it is: it isn't made larger");
    await app.place(`stage-watchers ${ben.name}`);
    ok("we're told that ben watches");
    await app.move([600, 292]);
    check(!app.has('stage-mute') && !app.has('stage-quality') && app.has('stage-larger'), 'its bar has nothing for a sound, nor for how much of it comes');
    await app.click('row Notes');
    await app.gone('stage-screen');
    await rest(600);
    check(!app.has('corner'), "it doesn't come along in the corner");
    await app.click('row Climbers');
    await app.place('stage-screen');
    await app.click('screen');
    await app.gone('stage-screen');
    await app.gone('bar-sharing');
    await benSeesNothing('stopped under the list, and nobody sees it');

    // ---- what's heard with it
    const benHears = (is, what) => until(what, async () => { const loud = await level(ben.page, true); return is ? loud > 0.1 : loud >= 0 && loud < 0.01; }, 15000).then(() => ok(what));
    const program = room.program();
    await picks();
    await app.click(source);
    await rest(300);
    await app.click('go-live');
    await app.place('stage-screen');
    await ben.page.click('.call-panel button:has-text("Watch Stream")', LONG);
    await benHears(true, 'ben hears what another program here plays');
    program.kill();
    await once(program, 'exit');
    await until('his voice here', async () => await room.loudest(1500) > 0.02);
    await benHears(false, "and not what we play: himself, who's heard here");
    const later = room.program();
    await benHears(true, 'one that begins later is heard too');
    await app.click('screen');
    await app.gone('stage-screen');
    await benHears(false, 'it ends with the screen');
    await picks();
    await app.click(source);
    await app.click('share-sound');
    await rest(300);
    await app.click('go-live');
    await benWatches('unticked, only the window is shared');
    await rest(1000);
    await benHears(false, 'without a sound');
    later.kill();
    await app.click('screen');
    await app.gone('stage-screen');
    await benSeesNothing('stopped again');

    // ---- its end
    await picks();
    await app.doubleClick(source);
    await app.gone('go-live');
    await benWatches('pressed twice, a window is shared at once');
    await closes();
    await app.gone('stage-screen');
    await app.gone('bar-sharing');
    check(!app.has('screen-trouble'), "the window's closed: it's over, and nothing's wrong");
    await benSeesNothing('for ben too');
    closes = opens(display, NAME, '+100+760');
    await until('the window', () => isThere(NAME));
    await rest(700);
    check(!app.has('stage-screen'), "one of the same name isn't shared by itself");
    for (let again = 0; !app.has('trouble'); again += 1) {
      if (again === 3) throw new Error('It always went from the list first');
      if (again) { await app.key('Escape'); await app.gone('go-live'); closes = opens(display, NAME, '+100+760'); await until('the window', () => isThere(NAME)); }
      await picks();
      await app.click(source);
      await closes();
      await app.click('go-live');
      // What there is may have been looked for just then, and the window is gone from the list: then nothing's chosen.
      await until('what comes of it', () => app.has('trouble') || !app.has(source));
      await rest(300);
    }
    check(app.has('go-live') && !app.has('bar-sharing'), "closed before it's shared: pick again");
    await app.gone(source);
    ok('and it goes from the list');
    await rest(300);
    await app.click('tab-screens');
    await app.place('source Entire screen');
    await rest(300);
    await app.click('source Entire screen');
    await app.gone('trouble');
    await app.click('go-live');
    await app.place('stage-screen');
    ok('all of the screen');
    await app.click('call-screen');
    await app.gone('stage-screen');

    // ---- another call, and less allowed
    await app.click('call-screen');
    await app.place('go-live');
    await app.key('Escape');
    await app.gone('go-live');
    await hangsUp(app);
    limit = { resolution: '720', frameRate: 15 };
    await comesIn(app);
    await rest(800);
    check(!app.has('bar-sharing'), "in the next call it isn't shared by itself");
    await app.click('call-screen');
    await app.place('quality-limited');
    await app.move([600, SIZE.height - 20]);
    await rest(300);
    await app.picture(join(out, 'limited-native.png'), { moves: true });
    ok('the server allows less, and it says so');
    await app.click('source Entire screen');
    await app.place('share-sound');
    room.falls();
    await rest(300);
    await app.click('go-live');
    await app.place('screen-trouble');
    check(app.has('bar-sharing'), "without a sound server the screen's shared, and we're told that its sound isn't");
    await rest(300);
    await app.picture(join(out, 'silent-native.png'), { moves: true });
  });
  for (const what of SHOTS) {
    for (const theme of themes) {
      const [native, todays] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
      const cut = IN_BROWSER.includes(what) ? join(out, `${what}-${theme}-native-page.png`) : native;
      if (cut !== native) execFileSync('convert', [native, '-crop', `${SIZE.width}x${HEIGHT}+0+${BAR}`, '+repage', cut]);
      console.log(`${what} ${theme}: ${sideBySide(cut, todays, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
    }
  }
} finally {
  for (const it of opened) it.kill();
  await today.close();
  await room?.close();
  rmSync(folder, { recursive: true, force: true });
}
