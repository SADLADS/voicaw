// Dragging a guild's channels and categories, beside today's app. Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/channel-drag.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { mkdirSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-channel-drag-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const LIST = { x: 72, y: 0, width: 300, height: 460 };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const MANAGE_CHANNELS = 1 << 4;
/** They may not drag any. */
let isLimited = false;
/** There's a category that the server doesn't know. */
let isHaunted = false;
const change = (path, said) => {
  if (said?.my_permissions == null || !/\/guilds\/\d+$/.test(path)) return;
  if (isLimited) said.my_permissions &= ~MANAGE_CHANNELS;
  if (isHaunted) said.categories.push({ ...said.categories[0], id: 999999, name: 'Ghosts', position: 999 });
};
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const ann = await signUp(today.browser, 'ann');
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const { id: guild } = await anns('POST', 'guilds', { name: 'Club' });
  const layout = () => anns('GET', `guilds/${guild}`);
  const first = await layout();
  const general = first.channels.find((channel) => channel.type === 'text');
  const texts = first.categories.find((category) => category.id === general.category_id);
  const adds = async (name, categoryId) => (await anns('POST', `guilds/${guild}/channels`, { name, categoryId })).id;
  await adds('lobby', null);
  for (const name of ['films', 'books', 'chores']) await adds(name, texts.id);
  await anns('POST', `guilds/${guild}/categories`, { name: 'Games' });
  await anns('POST', `guilds/${guild}/categories`, { name: 'Empty' });
  const games = (await layout()).categories.find((category) => category.name === 'Games');
  await adds('chess', games.id);
  await adds('go', games.id);
  ok('a guild with some channels');

  const sorted = (all) => [...all].sort((a, b) => a.position - b.position || a.id - b.id);
  /** Its channels as they're listed, by category. */
  const listed = async () => {
    const { channels, categories } = await layout();
    const of = (id) => sorted(channels).filter((channel) => (channel.category_id ?? null) === id).map((channel) => channel.name).join(' ');
    return [`: ${of(null)}`, ...sorted(categories).map((category) => `${category.name}: ${of(category.id)}`)].join(' | ');
  };

  const asMade = await listed();

  // What's taken, and beside what it's held: over that one's top half, or under all.
  const HELD = { channel: ['chess', 'films'], open: ['general', 'go'], category: ['Games', texts.name] };
  const isCategory = (name) => [texts.name, 'Games', 'Empty', 'Ghosts'].includes(name);

  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    const middle = async (name) => {
      const it = page.locator(isCategory(name) ? '.guild-category-header' : '.guild-channel', { hasText: name });
      const { x, y, width, height } = await it.boundingBox();
      return [x + width / 2, y + height / 2];
    };
    await page.locator('.guild-channel', { hasText: 'films' }).waitFor();
    // What comes with later pieces.
    await page.addStyleTag({ content: '.guild-events-button, .guild-channel-chat-button { display: none !important; }' });
    await rest(600);
    for (const [what, [taken, beside]] of Object.entries(HELD)) {
      const [x, y] = await middle(taken);
      const [, there] = await middle(beside);
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x, y + 10);
      await page.mouse.move(x, there - 6, { steps: 4 });
      await rest(400);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: LIST });
      await page.mouse.move(x, y);
      await page.mouse.up();
      await rest(200);
    }
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':87', theme: themes[0], change }, async (first, { mine, start }) => {
    let app = first;
    const thing = (name) => (isCategory(name) ? `category ${name}` : `channel ${name}`);
    const middle = async (name) => {
      const [x, y, width, height] = await app.place(thing(name));
      return [x + width / 2, y + height / 2];
    };
    /** Holds one so far from the middle of another. */
    const holds = async (taken, beside, by = -6) => {
      const [x, y] = await middle(taken);
      const [, there] = await middle(beside);
      await app.grab([x, y]);
      await app.move([x, y + 10]);
      await app.move([x, (y + there) / 2]);
      await app.move([x, there + by]);
      await rest(150);
      return [x, y];
    };
    const drags = async (...way) => { await holds(...way); await app.drop(); await rest(300); };
    const goes = async () => {
      await app.click('guild Club');
      await app.place('channel general');
      await rest(400);
      await app.click('channel general');
      await rest(400);
    };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');

    if (!process.argv.includes('--acting')) {
      const seen = async (theme) => {
        await goes();
        for (const [what, way] of Object.entries(HELD)) {
          const from = await holds(...way);
          await rest(250);
          await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
          await app.move(from);
          await app.drop();
          await rest(200);
        }
      };
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const what of Object.keys(HELD)) {
          const [native, now] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${LIST.width}x${LIST.height}+${LIST.x}+${LIST.y + 32}`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, now, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
      check(await listed() === asMade, 'nothing was moved');
    }
    if (process.argv.includes('--pictures')) return;

    await goes();
    const T = texts.name;
    const is = async (wants, what) => {
      let now;
      try { await until(what, async () => { now = await listed(); return now.includes(wants); }, 5000); } catch (error) { throw new Error(`${error.message}: ${now}`); }
      ok(what);
    };
    /** Whether they're listed in this order. */
    const inOrder = async (...names) => {
      const places = [];
      for (const name of names) places.push((await middle(name))[1]);
      return places.every((y, at) => at === 0 || places[at - 1] < y);
    };
    await drags('chores', 'films');
    check(await inOrder('general', 'chores', 'films', 'books'), 'it is listed there');
    await is(`${T}: general chores films books`, 'a channel dragged before another');
    // The lower half of a category's head is the start of it, even of an empty one.
    await drags('books', 'Empty', 7);
    await is('Empty: books', 'into an empty category');
    await drags('lobby', 'chess');
    await is('Games: lobby chess go', 'into another');
    await drags('films', T, -7);
    await is(': films |', 'out of all of them');
    await drags('Games', T);
    check(await inOrder('films', 'Games', 'lobby', 'chess', 'go', T, 'general'), 'its channels went with it');
    await is(`Games: lobby chess go | ${T}:`, 'a category dragged before another');

    // Let go where it was: not a click either.
    const [x, y] = await holds('Games', 'Games', 8);
    await app.move([x, y]);
    await app.drop();
    await rest(300);
    check(app.has('channel go'), 'the category is still open');
    await app.click('category Games');
    await app.gone('channel go');
    await app.click('category Games');
    await app.place('channel go');
    ok('letting go is no click, and a click still is one');

    for (let at = 0; at < 22; at += 1) await adds(`room-${at}`, games.id);
    await app.place('channel room-21');
    await rest(400);
    const top = (await middle('films'))[1];
    const [listX, listY, , high] = await app.place('channels');
    const [fromX, fromY] = await middle('films');
    await app.grab([fromX, fromY]);
    for (let at = 0; at < 90; at += 1) await app.move([listX + 60 + (at % 2), listY + high - 8]);
    await rest(200);
    await app.picture(join(out, 'scrolled.png'), { moves: true });
    await app.drop();
    await rest(300);
    check((await middle('Games'))[1] < top - 200, 'the list was scrolled');
    await is('Empty: books films', 'the list scrolls at its edge');

    isHaunted = true;
    app = await start();
    await goes();
    await app.wheel('channels', 40);
    await rest(300);
    const was = await listed();
    await drags('films', 'Ghosts', 7);
    await until('it to go back', async () => inOrder('books', 'films', 'Ghosts'), 5000);
    check(await listed() === was, 'nothing changed');
    ok('what the server refuses goes back');
    isHaunted = false;

    isLimited = true;
    app = await start();
    await goes();
    const before = await listed();
    await app.wheel('channels', 40);
    await rest(300);
    await drags('films', 'books');
    check(await inOrder('books', 'films') && await listed() === before, 'it is where it was');
    ok('not for those who may not');
  });
} finally {
  await today.close();
}
