// The Games tab of what there is to share, in the real program and beside today's app: a pretend game of Steam's that's being played, in
// a Steam folder of its own. Only Windows can look into games (screen/tests/windows.rs): here its window is shared, and it says why.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins
//   node compare/games.mjs <folder for pictures> [themes, or all]
import { execFileSync, spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { LONG, camera, climbers, joins } from './sharing.mjs';
import { startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-games-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); console.log(`  ok   ${what}`); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-games-room-'));
const display = process.env.DRIVE_DISPLAY ?? ':94';
const [NAME, APP] = ['Caves', '30'];
const [WIDE, HIGH] = [320, 180];
const WINDOW = `
import tkinter
it = tkinter.Tk()
it.title("${NAME}"); it.geometry("${WIDE}x${HIGH}+100+760")
tkinter.Frame(it, bg="#bb5522", width=${WIDE}, height=${HIGH}).pack()
it.mainloop()
`;
const steam = join(folder, '.local/share/Steam/steamapps');
mkdirSync(steam, { recursive: true });
writeFileSync(join(steam, `appmanifest_${APP}.acf`), `"AppState" { "appid" "${APP}" "name" "${NAME}" "installdir" "caves" }`);
const thumbnail = join(folder, 'thumbnail.png');
execFileSync('convert', ['-size', `${WIDE}x${HIGH}`, 'xc:#bb5522', thumbnail]);

const today = await startToday(fakeMicArgs());
let [room, game] = [];
try {
  room = await quietRoom(folder);
  const { ann, ben, url } = await climbers(today.browser);
  await ben.page.click('button[aria-label="Start a group call"]:not([disabled])', LONG);
  await camera(ben);

  // ---- today's, as its desktop app has it on Windows
  const { page } = ann;
  await page.setViewportSize(SIZE);
  await page.addInitScript(([name, thumbnail]) => {
    const window1 = { id: 'window:1', name, kind: 'window', thumbnail, icon: null };
    const given = { platform: 'linux', getScreenSources: async () => ({ canShareSound: true, soundFrom: null, games: [{ hwnd: '1', name, sourceId: 'window:1', thumbnail, icon: null }], sources: [{ id: 'screen:1', name: 'Entire screen', kind: 'screen', thumbnail: null, icon: null }, window1] }) };
    window.voicawDesktop = new Proxy(given, { get: (it, what) => (what in it ? it[what] : typeof what === 'string' && what.startsWith('on') ? () => () => {} : async () => null) });
  }, [NAME, `data:image/png;base64,${readFileSync(thumbnail).toString('base64')}`]);
  await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
  await page.goto(url);
  await joins(ann);
  await page.waitForFunction(() => document.querySelector('.call-panel-video video')?.videoWidth > 0, null, LONG);
  await page.click('.call-panel button[aria-label="Share your screen"]');
  await page.click('.screen-picker-source');
  for (const theme of themes) {
    await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
    await page.mouse.move(600, SIZE.height - 110);
    await rest(300);
    await page.screenshot({ path: join(out, `games-${theme}-today.png`) });
  }
  await page.context().close();
  await ben.page.waitForFunction((name) => !document.querySelector('.call-panel').textContent.includes(name), ann.name, LONG);

  // ---- this one's
  // Not its caches, or it would draw its letters anew.
  const env = { ...room.env, HOME: folder, XDG_CACHE_HOME: join(homedir(), '.cache'), VOICAW_DRIVE_GAMES: '1' };
  await used(out, { display, theme: themes[0], env }, async (app, { mine, start }) => {
    const env = { ...process.env, DISPLAY: display, SteamAppId: APP };
    const plays = async () => {
      game = spawn('python3', ['-c', WINDOW], { env, stdio: 'ignore' });
      // Whose it is: games say so, this window doesn't by itself.
      const says = ['-name', NAME, '-f', '_NET_WM_PID', '32c', '-set', '_NET_WM_PID', `${game.pid}`];
      await until('the game', () => { try { execFileSync('xprop', says, { env, stdio: 'ignore' }); return true; } catch { return false; } });
    };
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      if (!game || game.exitCode !== null || game.killed) await plays();
      await app.click('row Climbers');
      // The server takes somebody who left out ten seconds later, if they aren't back.
      await rest(theme === themes[0] ? 0 : 11000);
      await app.click('join-call');
      await app.place(`other-seen ${ben.name}`);
      await app.click('call-screen');
      await app.place('tab-games');
      await rest(400);
      check(app.has(`source ${NAME}`) && !app.has('source Entire screen'), `${theme}: it opens with the games, as one is played`);
      await app.click(`source ${NAME}`);
      await app.move([600, SIZE.height - 110]);
      await rest(300);
      await app.picture(join(out, `games-${theme}-native.png`), { moves: true });
      if (theme === themes[0]) {
        await app.click('tab-windows');
        await app.place(`source ${NAME}`);
        await app.click('tab-games');
        await app.click('go-live');
        await app.place('stage-screen');
        await app.place('screen-trouble');
        check(app.has('bar-sharing'), "it can't be looked into here: its window is shared, and it says why");
        await rest(300);
        await app.picture(join(out, 'window-native.png'), { moves: true });
        await app.click('call-screen');
        await app.gone('stage-screen');
        game.kill();
        await app.click('call-screen');
        await app.place('source Entire screen');
        check(!app.has('tab-games'), 'without a game there are only screens and windows');
      }
      await app.key('Escape');
      await app.gone('go-live');
      await app.click('call-hang-up');
      await app.place('join-call');
    }
  });
  for (const theme of themes) {
    const [native, todays] = ['native', 'today'].map((whose) => join(out, `games-${theme}-${whose}.png`));
    console.log(`games ${theme}: ${sideBySide(native, todays, join(out, `games-${theme}.png`)).toFixed(2)} % differs`);
  }
} finally {
  game?.kill();
  await today.close();
  await room?.close();
  rmSync(folder, { recursive: true, force: true });
}
