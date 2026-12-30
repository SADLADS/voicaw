// The list of conversations and who's logged in under it, with the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive
//   node compare/home.mjs <folder for pictures> [themes, or all]
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-home-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
/** The left side, which is what's compared. */
const SIDE = { width: 340, height: SIZE.height - 32 };
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const today = await startToday();
const { devices, makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');

/** As whoever's logged in to a page of today's. */
const asked = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/${path}`, { method, headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid }, body: body && JSON.stringify(body) });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json().catch(() => null);
}, [method, path, body]);

async function newGroup(page, name, others) {
  await page.goto(`${WEB}/dm/friends`);
  await page.click('button[aria-label="New group"]');
  if (name) await page.fill('input[aria-label="Group name"]', name);
  for (const other of others) await page.check(`.user-picker-row:has-text("${other.name}") input`);
  await page.click('button:has-text("Create Group")');
  await page.waitForURL('**/dm/g/**');
  return page.url().split('/').pop();
}

try {
  const names = ['ann', 'ben', 'cat', 'dan', 'eve', 'fay'];
  const [ann, ben, cat, dan, eve, fay] = await Promise.all(names.map((name) => signUp(today.browser, name, name === 'dan' ? devices['Pixel 7'] : undefined)));
  await makeFriends(ann, ben, cat, dan, eve);
  // How a page's own connection can say what somebody's playing.
  await dan.page.context().addInitScript(() => {
    const { WebSocket: Theirs } = window;
    window.WebSocket = class extends Theirs { constructor(...given) { super(...given); window.connection = this; } };
  });
  await dan.page.goto(`${WEB}/dm/friends`);
  await dan.page.waitForFunction(() => window.connection?.readyState === 1);
  await asked(ben.page, 'PUT', 'profile', { displayName: 'Ben & Jerry', customStatus: 'Out walking until it gets dark, then home', customStatusEmoji: '🥾' });
  await asked(ann.page, 'PUT', 'profile', { customStatus: 'Here 🎉' });
  await asked(fay.page, 'PUT', `friends/${ann.id}`);
  const picture = join(out, 'picture.png');
  execFileSync('convert', ['-size', '400x400', 'gradient:#2a6fdb-#f0a020', picture]);
  await cat.page.goto(`${WEB}/settings/profile`);
  await cat.page.setInputFiles('input[aria-label="Choose a profile picture"]', picture);
  await cat.page.click('.image-cropper button:has-text("Apply")');
  await cat.page.waitForSelector('.user-profile-avatar img[src*="/profile-pics/"]', { timeout: 20000 });
  const climbers = await newGroup(ben.page, 'Climbers', [ann, cat, dan]);
  const unnamed = await newGroup(ben.page, '', [ann, cat]);
  await send(ben.page, 'Is anybody here?');
  await openChat(cat.page, ann.id);
  await send(cat.page, 'Hello');
  await openChat(ben.page, ann.id);
  await send(ben.page, 'And hello');
  await rest(500);
  await cat.page.context().close();
  await asked(ann.page, 'PUT', `conversation-settings/dm/${eve.id}`, { pinned: true, mute: { duration: null } });
  await asked(ann.page, 'PUT', `conversation-settings/group/${unnamed}`, { mute: { duration: 3600 } });
  ok('some people, groups and what they said');

  // Today's, in each theme.
  const page = ann.page;
  await page.goto(`${WEB}/dm/friends`);
  await page.waitForSelector(`.dm-user:not(.dm-group):has-text("${cat.name}") .status-icon.offline`, { timeout: 60000 });
  // The server only hears it once it knows whose connection it is.
  await until("what dan's playing", async () => {
    await dan.page.evaluate(() => window.connection.send(JSON.stringify({ type: 'activity', activities: [{ name: 'Hades', type: 0, start: Date.now() }] })));
    return page.waitForSelector('.activity-line', { timeout: 2000 }).then(() => true, () => false);
  }, 20000);
  await page.setViewportSize({ width: SIZE.width, height: SIDE.height });
  for (const theme of themes) {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/dm/friends`);
    await page.waitForSelector('.dm-group-name:has-text("Climbers")');
    await page.waitForSelector('.activity-line');
    await page.mouse.move(SIZE.width - 5, 5);
    await rest(500);
    await page.screenshot({ path: join(out, `list-${theme}-today.png`), clip: { x: 0, y: 0, ...SIDE } });
    // The same again with one under the pointer, and another open.
    await page.click(`.dm-user:has-text("${dan.name}")`);
    await page.hover('.dm-user:has-text("Ben & Jerry")');
    await rest(500);
    await page.screenshot({ path: join(out, `open-${theme}-today.png`), clip: { x: 0, y: 0, ...SIDE } });
  }
  // It'd be a second place where they're here.
  await page.goto('about:blank');

  await used(out, { display: ':94', theme: themes[0] }, async (app, { between, mine, start }) => {
    const row = (one) => `row ${one.name ?? one}`;
    const picture = async (what, theme) => {
      const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
      await app.picture(`${native}.whole.png`);
      execFileSync('convert', [`${native}.whole.png`, '-crop', `${SIDE.width}x${SIDE.height}+0+32`, '+repage', native]);
      rmSync(`${native}.whole.png`);
      const differs = sideBySide(native, theirs, join(out, `${what}-${theme}.png`));
      console.log(`  ${what} ${theme}: ${differs.toFixed(2)} % differs`);
    };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    for (const one of ['Climbers', dan, 'Ben & Jerry', cat, eve]) await app.place(row(one));
    ok('everybody is in the list, and a group by its name');
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      await app.place(row('Climbers'));
      await app.click('row Friends');
      await app.move([SIZE.width - 5, 60]);
      // Who's here, and their pictures.
      await rest(1500);
      await picture('list', theme);
      await app.click(row(dan));
      await app.move(row('Ben & Jerry'));
      await rest(1500);
      await picture('open', theme);
    }

    const above = async (one, other) => (await app.place(row(one)))[1] < (await app.place(row(other)))[1];
    await ben.page.goto(`${WEB}/dm/g/${climbers}`);
    await ben.page.waitForSelector('#dm-input');
    await send(ben.page, 'Look');
    await until('the group that was written in last to be first', () => above('Climbers', 'Ben & Jerry'));
    if (!await above(eve, 'Climbers')) throw new Error("Not so: what's pinned stays on top");
    ok("what was written in last is first, under what's pinned");
    await asked(ben.page, 'PUT', 'profile', { displayName: 'Benedict' });
    await app.place(row('Benedict'));
    await app.gone(row('Ben & Jerry'));
    ok('a new name is there at once');
    await fay.page.context().close();
    await newGroup(ben.page, 'Swimmers', [ann, dan]);
    await app.place(row('Swimmers'));
    ok('a new group is there at once, by its name');

    // The lists are kept as the server last gave them.
    app = await start();
    await app.place(row('Swimmers'));
    await rest(1000);
    await app.close();
    await between.close();
    app = await start();
    await app.place(row('Swimmers'));
    await app.place(row('Benedict'));
    ok('and without the server, all of it is as it was');
    await between.open();
    await app.gone('strip');
    await app.click('settings');
    await app.gone('user-panel');
    await app.click('bird');
    await app.place('user-panel');
    ok('to Settings and back');

    await page.goto(`${WEB}/dm/friends`);
    await asked(page, 'DELETE', 'sessions');
    await app.place('log-in');
    await rest(500);
    await app.close();
    const kept = execFileSync('find', [join(mine.home, 'voicaw'), '-type', 'f']).toString();
    console.log(kept.trim().split('\n').map((file) => `       ${file.slice(mine.home.length + 1)}`).join('\n'));
    ok('logged out: what is left on the computer is above');
  });
} finally {
  await today.close();
}
console.log(`Pictures in ${out}`);
