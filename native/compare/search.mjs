// Searching a chat, with the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive
//   node compare/search.mjs <folder for pictures> [themes, or all] [--pictures | --does]
// --pictures: only those. --does: only what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-search-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const [draws, does] = [!process.argv.includes('--does'), !process.argv.includes('--pictures')];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar, what's compared. */
const PART = { x: 600, y: 0, width: SIZE.width - 600, height: HEIGHT };
const AWAY = [200, 420];
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');

try {
  const [me, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  const { page } = me;
  await makeFriends(me, ben, cat);
  await page.goto(`${WEB}/dm/friends`);
  await page.click('button[aria-label="New group"]');
  await page.fill('input[aria-label="Group name"]', 'Climbers');
  for (const one of [ben, cat]) await page.check(`.user-picker-row:has-text("${one.name}") input`);
  await page.click('button:has-text("Create Group")');
  await page.waitForURL('**/dm/g/**');
  await send(page, 'Bring ropes');
  await page.waitForSelector('.message-scroller :text("Bring ropes")');
  await openChat(page, ben.id);
  await openChat(ben.page, me.id);
  await send(ben.page, 'The **treasure** map is under the old oak');
  await send(ben.page, `The menu: ${WEB}/dm/notes`);
  await page.waitForSelector('.message-scroller :text("The menu")');
  await send(page, `Look for treasure, @${ben.name}`);
  await page.keyboard.press('Enter');
  // More than one page of what's found; with `--does`, more than one of what the server gives at once.
  const many = does ? 110 : 12;
  for (let at = 1; at <= many; at += 1) await send(ben.page, `chatter ${at}`);
  await page.waitForSelector(`.message-scroller :text("chatter ${many}")`);
  ok(`a group, and a chat with ${many} messages and some more`);

  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  // Its call isn't there yet.
  const hides = '.chat-recipient-header .chat-call-button:not(.pins-button) { display: none !important; } .pins-button { margin-left: auto !important; }';
  /** What's typed for each picture, and whether Enter's pressed. */
  const PICTURES = { filters: [''], people: ['from:'], has: ['has:'], day: ['before:20/10/2026'], found: ['treasure', true], none: ['zebra', true], wrong: ['from:nobody', true] };
  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await openChat(page, ben.id);
    await page.reload();
    await page.addStyleTag({ content: hides });
    await page.waitForSelector(`.message-scroller :text("chatter ${many}")`);
    await rest(1000);
    for (const [what, [text, enters]] of Object.entries(PICTURES)) {
      const box = page.locator('.guild-search-input');
      await box.click();
      await box.fill(text);
      if (enters) {
        await page.keyboard.press('Enter');
        await page.waitForSelector('.search-panel .search-result, .search-panel .pins-panel-empty, .search-panel .error-text');
      }
      await page.mouse.move(...AWAY);
      await rest(400);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PART });
      if (enters) await page.click('.search-panel button[aria-label="Close"]');
    }
  };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96', theme: themes[0] }, async (app, { between, mine, start }) => {
    await app.place('name');
    await app.click('name');
    await app.type(me.name);
    await app.click('password');
    await app.type(me.password);
    await app.key('Return');
    const opens = async () => {
      // Until every chat's there, they move.
      await app.place('row Climbers');
      await rest(700);
      await app.click(`row ${ben.name}`);
      await app.place('search-box');
      await rest(700);
    };
    const writes = async (text) => {
      await app.click('search-box');
      await app.key('ctrl+a');
      await app.key('BackSpace');
      if (text) await app.type(text);
    };
    const shot = async (what, theme) => {
      await app.move([AWAY[0], AWAY[1] + 32]);
      await rest(400);
      await app.picture(join(out, `${what}-${theme}-native.png`));
    };
    if (draws) for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      const seen = async () => {
        await opens();
        for (const [what, [text, enters]] of Object.entries(PICTURES)) {
          await writes(text);
          if (enters) { await app.key('Return'); await app.place('results'); await rest(500); }
          await shot(what, theme);
          if (enters) { await app.click('close-results'); await app.gone('results'); }
        }
      };
      await Promise.all([drawn(theme), seen()]);
      for (const what of Object.keys(PICTURES)) {
        const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
        execFileSync('mogrify', ['-crop', `${PART.width}x${PART.height}+${PART.x}+${PART.y + 32}`, '+repage', native]);
        console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (!does) return;
    if (!draws) await opens();
    /** Which messages of ben's chat are which, the oldest first. */
    const ids = await ben.page.evaluate(async (other) => {
      const headers = { 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid };
      const all = [];
      for (;;) {
        const some = await (await fetch(`/api/dm-messages/${other}?limit=100${all.length ? `&before=${all[0]}` : ''}`, { headers })).json();
        if (!some.length) return all;
        all.unshift(...some.map((one) => one.id));
      }
    }, me.id);
    const [map, menu, look, first] = ids;
    const last = ids.at(-1);
    const finds = async (text, ...those) => {
      await writes(text);
      await app.key('Return');
      for (const id of those) await app.place(`message ${id}`);
      if (!those.length) await app.place('no-results');
    };

    between.slows(1500);
    await writes('treas');
    await app.key('Return');
    // The server's asked what there is, then for the first of two pages.
    await rest(3800);
    await app.picture(join(out, 'reading.png'));
    between.slows(0);
    for (const id of [look, map]) await app.place(`message ${id}`);
    await app.picture(join(out, 'first.png'));
    await app.click(`jump ${map}`);
    await rest(1000);
    await app.picture(join(out, 'jumped.png'));
    ok('found by how a word starts, and jumped to, though it was not loaded');

    await finds('has:link', menu);
    if (app.has(`message ${map}`)) throw new Error('What has no link was found too');
    await finds(`from:${me.name} treasure`, look);
    if (app.has(`message ${map}`)) throw new Error("Somebody else's was found too");
    await finds(`mentions:${ben.name}`, look);
    await finds('"chatter 11"', first + 10);
    if (app.has(`message ${last}`)) throw new Error('"chatter 11" is not "chatter 110"');
    const day = (by) => { const at = new Date(); at.setDate(at.getDate() + by); return at.toLocaleDateString('sv'); };
    await finds(`treasure before:${day(0)}`);
    await finds(`treasure after:${day(-1)}`, look, map);
    ok('by who, about whom, with what, a phrase, and a day');

    await finds('chatter', last);
    await app.click('oldest');
    await app.place(`message ${first}`);
    const down = async () => { for (let at = 0; at < 8; at += 1) await app.wheel('results', 12); };
    await down();
    await app.click('more-results');
    await rest(700);
    await down();
    await app.picture(join(out, 'more.png'));
    await app.place(`message ${first + 49}`);
    ok('the oldest first, and more of them');

    await writes('');
    await app.key('Down');
    await app.key('Tab');
    await rest(300);
    await app.type(ben.name.slice(0, 3));
    await rest(300);
    await app.key('Return');
    await rest(300);
    await app.picture(join(out, 'picked.png'));
    await app.key('Return');
    await app.place(`message ${look}`);
    ok('filters and people are picked with the keyboard');
    await writes('');
    await app.click('offer 2');
    await app.place('offer 6');
    await app.click('offer 0');
    await app.key('Return');
    await app.place(`message ${menu}`);
    ok('and with the mouse');

    await writes('treasure after:');
    await app.place(`day ${day(0)}`);
    await app.key('Left');
    await app.key('Return');
    await app.gone('search-offers');
    await app.key('Return');
    await app.place(`message ${map}`);
    await writes('treasure before:');
    await app.click('month-after');
    await rest(300);
    await app.picture(join(out, 'month.png'));
    const next = new Date();
    next.setMonth(next.getMonth() + 1, 15);
    await app.click(`day ${next.toLocaleDateString('sv')}`);
    await app.gone('search-offers');
    await app.key('Return');
    await app.place(`message ${map}`);
    ok('a day is picked with the arrows, and with the mouse from another month');

    // In the day, Escape only closes its calendar.
    await app.click('search-box');
    await app.key('End');
    await app.key('Left');
    await app.place('search-offers');
    await app.key('Escape');
    await app.gone('search-offers');
    await app.place('results');
    await app.click('search-box');
    await app.key('End');
    await app.key('Escape');
    await app.gone('results');
    await finds('treasure', map);
    await app.click(AWAY);
    await app.gone('results');
    await finds('treasure', map);
    await app.click('clear-search');
    await app.gone('results');
    await app.place('offer 0');
    await app.type('menu');
    await app.key('Return');
    await app.place(`message ${menu}`);
    ok('closed by Escape and a press elsewhere; emptied, it is written in again');

    await ben.page.evaluate(async (id) => {
      const headers = { 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid };
      const answer = await fetch(`/api/messages/${id}`, { method: 'DELETE', headers });
      if (!answer.ok) throw new Error(`${answer.status}`);
    }, map);
    await finds('treasure', look);
    if (app.has(`message ${map}`)) throw new Error('A deleted message was found');
    ok('what is deleted is not found any more');

    await app.click('row Climbers');
    await rest(700);
    await writes('ropes');
    await app.key('Return');
    await app.place('results');
    await rest(500);
    if (app.has('no-results')) throw new Error('Nothing was found in the group');
    await app.picture(join(out, 'group.png'));
    ok('a group');
    await between.close();
    await app.click(`row ${ben.name}`);
    await rest(700);
    await finds('treasure', look);
    ok('without the server, in what this device kept');
  });
} finally {
  await today.close();
}
