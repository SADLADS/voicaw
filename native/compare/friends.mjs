// The Friends page and somebody's menu, with the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive
//   node compare/friends.mjs <folder for pictures> [themes, or all] [--pictures]
// --pictures: only those, not what everything does. Seven people are a lot of memory: nothing else beside it.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-friends-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => one !== '--pictures');
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar: the page, without the list. */
const PART = { x: 320, y: 0, width: SIZE.width - 320, height: HEIGHT };
const PICTURES = ['pending', 'online', 'all', 'everyone', 'nobody', 'menu', 'add', 'wrong', 'added'];
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const today = await startToday();
const { makeFriends, signUp } = await import('../../e2e/helpers.mjs');

const asked = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/${path}`, { method, headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid }, body: body && JSON.stringify(body) });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json().catch(() => null);
}, [method, path, body]);

try {
  // Whoever's called admin is one here: they see everybody.
  // Not all at once: that's a lot of work on a busy computer.
  const some = (...names) => Promise.all(names.map((name) => signUp(today.browser, name)));
  const [me, ben, cat, dan] = await some('admin', 'ben', 'cat', 'dan');
  const [eve, fay, gus] = await some('eve', 'fay', 'gus');
  const { page } = me;
  for (const one of [ben, cat, dan]) await makeFriends(me, one);
  await asked(ben.page, 'PUT', 'profile', { displayName: 'Ben & Jerry', customStatus: 'Out walking until it gets dark', customStatusEmoji: '🥾' });
  await asked(eve.page, 'PUT', `friends/${me.id}`);
  await asked(page, 'PUT', `friends/${fay.id}`);
  for (const one of [ben, eve, fay, gus]) await one.page.goto(`${WEB}/dm/friends`);
  await dan.page.context().close();
  const relation = async (one) => {
    const all = await asked(page, 'GET', 'friends');
    return ['friends', 'incoming', 'outgoing'].find((list) => all[list].some((it) => String(it.id) === String(one.id))) ?? null;
  };
  const is = (one, what) => until(`${one.name} to be in ${what}`, async () => await relation(one) === what);
  ok('some people');

  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  await page.goto(`${WEB}/dm/friends`);
  await page.waitForSelector(`#dm-sidebar .dm-user:has-text("${dan.name}") .status-icon.offline`, { timeout: 60000 });
  const AWAY = [700, 640];
  const POINT = { x: 200, y: 20 };
  const theirs = (theme) => async (what) => {
    await page.mouse.move(...AWAY);
    await rest(400);
    await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PART });
  };
  const open = (tab) => page.click(`.friends-tab:has-text("${tab}")`);
  const drawn = async (theme) => {
    const shot = theirs(theme);
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/dm/friends`);
    await page.waitForSelector('.friends-tab:has-text("Everyone")');
    await open('Pending');
    await shot('pending');
    await open('Online');
    await page.waitForSelector('.friends-row .custom-status, .friends-row:has-text("Out walking")');
    await shot('online');
    await open('All');
    await page.waitForSelector(`.friends-row:has-text("${dan.name}") .status-icon.offline`);
    await shot('all');
    await page.click('.friends-row:has-text("Ben & Jerry")', { button: 'right', position: POINT });
    // What admins can do comes later.
    await page.evaluate(() => {
      const items = [...document.querySelectorAll('[role="menuitem"]')].filter((one) => ['Make Admin', 'Suspend Account'].includes(one.textContent.trim()));
      items.at(-1)?.nextElementSibling?.remove();
      items.forEach((one) => one.remove());
    });
    await shot('menu');
    await page.keyboard.press('Escape');
    await page.fill('.friends-search', 'nobody');
    await shot('nobody');
    await page.fill('.friends-search', '');
    await open('Everyone');
    await shot('everyone');
    await open('Add friend');
    await shot('add');
    await page.fill('.friends-add input', 'whoever');
    await page.click('.friends-add button');
    await page.waitForSelector('.friends-add .error-text');
    await shot('wrong');
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':98', theme: themes[0] }, async (app, { between, mine, start }) => {
    const friend = (one) => `friend ${one.name ?? one}`;
    const away = () => app.move([AWAY[0], AWAY[1] + 32]);
    const ours = (theme) => async (what) => {
      await away();
      await rest(400);
      await app.picture(join(out, `${what}-${theme}-native.png`));
    };
    const right = async (one) => {
      const [x, y] = await app.place(friend(one));
      await app.click([Math.round(x + POINT.x), Math.round(y + POINT.y)], 3);
    };
    const written = async (field, text) => { await app.click(field); await app.key('ctrl+a'); await app.key('BackSpace'); if (text) await app.type(text); };
    await app.place('name');
    await app.click('name');
    await app.type(me.name);
    await app.click('password');
    await app.type(me.password);
    await app.key('Return');

    const seen = async (theme) => {
      const shot = ours(theme);
      await app.click('tab-pending');
      await app.place(`Accept ${eve.id}`);
      await shot('pending');
      await app.click('tab-online');
      await app.place(friend('Ben & Jerry'));
      await shot('online');
      await app.click('tab-all');
      await app.place(friend(dan));
      await rest(800);
      await shot('all');
      await right('Ben & Jerry');
      await app.place('Remove Friend');
      await shot('menu');
      await app.key('Escape');
      await app.gone('Remove Friend');
      await written('search', 'nobody');
      await app.place('nobody');
      await shot('nobody');
      await written('search', '');
      await app.click('tab-everyone');
      await app.place(friend(gus));
      await shot('everyone');
      await app.click('tab-add');
      await shot('add');
      await written('username', 'whoever');
      await app.click('send-request');
      await app.place('trouble');
      await shot('wrong');
    };
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      await app.click('row Friends');
      await app.place('tab-everyone');
      // Both at once: neither changes anything.
      await Promise.all([drawn(theme), seen(theme)]);
      await page.fill('.friends-add input', gus.name);
      await page.click('.friends-add button');
      await page.waitForSelector('.friends-add-ok');
      await theirs(theme)('added');
      await written('username', gus.name);
      await app.gone('trouble');
      await app.key('Return');
      await app.place('asked');
      await ours(theme)('added');
      if (await relation(gus) !== 'outgoing') throw new Error('Not so: the server knows whom was asked');
      await asked(page, 'DELETE', `friends/${gus.id}`);
      for (const what of PICTURES) {
        const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
        execFileSync('mogrify', ['-crop', `${PART.width}x${PART.height}+${PART.x}+${PART.y + 32}`, '+repage', native]);
        console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (process.argv.includes('--pictures')) return;
    await page.goto(`${WEB}/dm/friends`);

    await app.click('row Notes');
    await app.click('row Friends');
    await app.click(`Accept ${eve.id}`);
    await is(eve, 'friends');
    await app.click('tab-all');
    await app.place(friend(eve));
    ok('somebody wants to be friends: that is what opens, and one press accepts');

    await asked(gus.page, 'PUT', `friends/${me.id}`);
    await app.click('tab-pending');
    await app.click(`Decline ${gus.id}`);
    await is(gus, null);
    await app.gone(friend(gus));
    await app.click(`Cancel ${fay.id}`);
    await is(fay, null);
    await app.place('nobody');
    ok('declined, and one of ours taken back');

    await app.click('tab-everyone');
    await app.click(`Add ${fay.id}`);
    await is(fay, 'outgoing');
    await right(fay);
    await app.click('Cancel Friend Request');
    await is(fay, null);
    await right(fay);
    await app.click('Add Friend');
    await is(fay, 'outgoing');
    await asked(fay.page, 'PUT', `friends/${me.id}`);
    await app.click('tab-online');
    await app.place(friend(fay));
    ok('asked in the list and in the menu; there as soon as they say yes');

    await app.click(`Remove ${fay.id}`);
    await app.place('dialog');
    await rest(300);
    if (await relation(fay) !== 'friends') throw new Error('Not so: it asks first');
    await app.picture(join(out, 'removing.png'));
    await app.click('confirm');
    await app.gone('dialog');
    await app.gone(friend(fay));
    await is(fay, null);
    ok('no friend any more, once that is confirmed');

    await app.click('tab-all');
    await written('search', 'BEN');
    await app.gone(friend(eve));
    await app.place(friend('Ben & Jerry'));
    await written('search', ben.name);
    await rest(300);
    await app.place(friend('Ben & Jerry'));
    ok('found by their name and by what they are really called');

    // A button by keyboard, not its row as well: from the search to the first row, its message, its remove.
    for (let at = 0; at < 3; at += 1) await app.key('Tab');
    await app.picture(join(out, 'keyboard.png'));
    await app.key('Return');
    await app.place('dialog');
    await app.key('Escape');
    await app.gone('dialog');
    await app.click(friend('Ben & Jerry'));
    await app.place('message-box');
    ok('the keyboard gets everywhere, and a row opens the chat');

    await app.click('row Friends');
    await between.close();
    await app.click('tab-add');
    await written('username', gus.name);
    await app.key('Return');
    await app.place('trouble');
    await app.click('tab-everyone');
    await app.click(`Add ${gus.id}`);
    await app.place('trouble');
    await app.picture(join(out, 'away.png'));
    ok('without the server it says that nothing was done');
  });
} finally {
  await today.close();
}
