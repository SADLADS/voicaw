// The menu of whoever's logged in, over their picture under the list, with the real program against today's server, beside
// today's app. Needs cargo build -p voicaw-app --features drive
//   node compare/account.mjs <folder for pictures> [themes, or all]
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-account-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
/** Where the menu is, in the window under its title bar. */
const PART = { x: 0, y: 380, width: 340, height: SIZE.height - 32 - 380 };
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const clipboard = (display) => execFileSync('python3', ['-c', "import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.clipboard_get(type='UTF8_STRING'), end='')"], { stdio: ['ignore', 'pipe', 'ignore'], env: { ...process.env, DISPLAY: display } }).toString();
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

const asked = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/${path}`, { method, headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid }, body: body && JSON.stringify(body) });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json().catch(() => null);
}, [method, path, body]);

try {
  const ann = await signUp(today.browser, 'ann');
  const { page } = ann;
  await asked(page, 'PUT', 'profile', { displayName: 'Annabel', customStatus: 'Here until it gets dark', customStatusEmoji: '🥾' });
  await page.setViewportSize({ width: SIZE.width, height: SIZE.height - 32 });
  for (const theme of themes) {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/dm/friends`);
    await page.click('.user-panel-me');
    await page.waitForSelector('.user-menu .status-icon.online');
    await page.mouse.move(SIZE.width - 5, 5);
    await rest(500);
    await page.screenshot({ path: join(out, `menu-${theme}-today.png`), clip: PART });
    await page.click('.user-menu-status');
    await page.mouse.move(SIZE.width - 5, 5);
    await rest(300);
    await page.screenshot({ path: join(out, `editing-${theme}-today.png`), clip: PART });
  }
  // The same page is asked how it is on the server, without being in the app.
  await page.goto(`${WEB}/privacy`);
  const now = async () => { const { custom_status: words, custom_status_emoji: emoji } = await asked(page, 'GET', 'profile'); return `${emoji ?? ''}|${words ?? ''}`; };
  const becomes = (what) => until(`it to be ${what}`, async () => await now() === what);

  await used(out, { display: ':97', theme: themes[0] }, async (app, { between, mine, start }) => {
    const picture = async (what, theme) => {
      const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
      await app.picture(`${native}.whole.png`, { moves: what === 'editing' });
      execFileSync('convert', [`${native}.whole.png`, '-crop', `${PART.width}x${PART.height}+${PART.x}+${PART.y + 32}`, '+repage', native]);
      rmSync(`${native}.whole.png`);
      console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
    };
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      await app.click('me');
      await app.place('user-menu');
      await app.move([SIZE.width - 5, 60]);
      await rest(1200);
      await picture('menu', theme);
      await app.click('status');
      await app.place('status-words');
      await app.move([SIZE.width - 5, 60]);
      await picture('editing', theme);
      await app.key('Escape');
      await app.gone('status-words');
    }
    ok('Escape only ends the editing');
    await app.key('Escape');
    await app.gone('user-menu');
    await app.picture(join(out, 'closed.png'));
    await app.click('me');
    await app.place('user-menu');
    await app.click('me');
    await app.gone('user-menu');
    await app.click('me');
    await app.place('user-menu');
    await app.click([700, 300]);
    await app.gone('user-menu');
    ok('Escape, a second press and one outside close it');

    await app.click('me');
    await app.click('status');
    await app.key('ctrl+a');
    await app.type('Back soon');
    await app.key('Return');
    await becomes('🥾|Back soon');
    await app.gone('status-words');
    ok('Enter saves the words, with the emoji');
    await app.click('status');
    await app.key('End');
    await app.type(', really');
    await app.click([700, 300]);
    await becomes('🥾|Back soon, really');
    await app.gone('user-menu');
    ok('and so does pressing elsewhere');

    await app.click('me');
    await app.click('status-emoji');
    await app.place('emoji-grid');
    await app.click('status-emoji');
    await app.gone('emoji-grid');
    await rest(300);
    if (app.has('emoji-grid')) throw new Error('The picker is there again');
    ok('pressing it again closes the picker, and not the menu');
    await app.click('status-emoji');
    await rest(500);
    await app.type('tada');
    await rest(300);
    await app.picture(join(out, 'picking.png'), { moves: true });
    await app.key('Return');
    await becomes('🎉|Back soon, really');
    await rest(300);
    if (app.has('emoji-grid')) throw new Error('The picker is there again');
    ok('an emoji is saved at once');
    await app.click('status');
    await app.click('no-status-emoji');
    await rest(200);
    if (await now() !== '🎉|Back soon, really') throw new Error('Saved before it was done with');
    await app.click('status-emoji');
    await rest(500);
    await app.type('hiking boot');
    await rest(300);
    await app.key('Return');
    await rest(500);
    await app.place('status-words');
    await app.type('!');
    await app.key('Return');
    await becomes('🥾|Back soon, really!');
    ok('or with the words, while they are changed, which goes on after picking it');
    await app.click('clear-status');
    await becomes('|');
    await app.gone('clear-status');
    ok('and all of it is cleared');

    await between.close();
    await app.place('strip');
    await app.click('status');
    await app.type('Nobody hears it');
    await app.key('Return');
    await app.place('status-trouble');
    await app.picture(join(out, 'trouble.png'), { moves: true });
    await app.place('status-words');
    await between.open();
    await app.gone('strip');
    await app.click('status-words');
    await app.key('Return');
    await becomes('|Nobody hears it');
    ok('without the server it says so, and what was written stays');

    await app.click('copy-id');
    await app.gone('user-menu');
    await until('the id', () => { try { return clipboard(app.display) === String(ann.id); } catch { return false; } });
    ok('their id is copied');
    const sessions = async () => (await asked(page, 'GET', 'sessions')).length ?? (await asked(page, 'GET', 'sessions')).sessions.length;
    const before = await sessions();
    await app.click('me');
    await app.click('log-out');
    await app.place('log-in');
    await until('the server to end it', async () => await sessions() === before - 1);
    ok('and they log out, here and on the server');
  });
} finally {
  await today.close();
}
console.log(`Pictures in ${out}`);
