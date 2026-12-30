// The menu of a conversation in the list, blocking, reporting, and what's unread on the rail, with the real program against
// today's server, beside today's app. Needs cargo build -p voicaw-app --features drive
//   node compare/menu.mjs <folder for pictures> [themes, or all] [--pictures]
// --pictures: only those, not what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-menu-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => one !== '--pictures');
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar, what's compared. */
const PARTS = {
  rail: { x: 0, y: 0, width: 340, height: HEIGHT },
  menu: { x: 0, y: 0, width: 800, height: HEIGHT },
  mutes: { x: 0, y: 0, width: 800, height: HEIGHT },
  muted: { x: 0, y: 0, width: 800, height: HEIGHT },
  report: { x: 250, y: 0, width: 600, height: HEIGHT },
};
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const clipboard = (display) => execFileSync('python3', ['-c', "import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.clipboard_get(type='UTF8_STRING'), end='')"], { stdio: ['ignore', 'pipe', 'ignore'], env: { ...process.env, DISPLAY: display } }).toString();
const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');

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
  await page.waitForSelector('#dm-input');
}

try {
  const [ann, ben, cat, dan, admin] = await Promise.all(['ann', 'ben', 'cat', 'dan', 'admin'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  await makeFriends(ann, ben, cat, dan, admin);
  await makeFriends(ben, dan);
  await newGroup(ben.page, 'Climbers', [ann, dan]);
  await send(ben.page, 'Up we go');
  // Not the last in the list: today's menu wouldn't fit under it with its call.
  await openChat(dan.page, ann.id);
  await send(dan.page, 'Hello');
  await openChat(cat.page, ann.id);
  for (let at = 1; at <= 11; at += 1) await send(cat.page, `Buy this ${at}`);
  await openChat(ben.page, ann.id);
  await send(ben.page, 'One');
  await send(ben.page, 'Two');
  // The app opens the latest one, which reads it: that's not to be one of those.
  await openChat(page, admin.id);
  await send(page, 'Good morning');
  await page.goto(`${WEB}/dm/friends`);
  await asked(page, 'PUT', `conversation-settings/dm/${dan.id}`, { mute: { duration: null } });
  ok('some people, and what they said');

  // Its call isn't there yet, nor what guilds have on the rail.
  const noCall = () => page.evaluate(() => {
    const call = [...document.querySelectorAll('[role="menuitem"]')].find((one) => one.textContent.trim() === 'Start Call');
    call?.nextElementSibling?.remove();
    call?.remove();
  });
  const entry = (one) => `#dm-sidebar .dm-user:has-text("${one.name}")`;
  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  const POINT = { x: 120, y: 20 };
  const drawn = async (theme) => {
    const shot = (what) => page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PARTS[what] });
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/dm/friends`);
    await page.addStyleTag({ content: '.rail-separator, .nav-item:has(.rail-add) { display: none !important; }' });
    await page.waitForSelector('.rail-unread-chat:nth-of-type(4)');
    await page.mouse.move(900, 5);
    await rest(700);
    await shot('rail');
    await page.click(entry(ben), { button: 'right', position: POINT });
    await noCall();
    await page.mouse.move(900, 5);
    await rest(300);
    await shot('menu');
    await page.hover('[role="menuitem"]:has-text("Mute Conversation")');
    await page.waitForSelector('text=For 3 hours');
    await rest(300);
    await shot('mutes');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await page.click(entry(dan), { button: 'right', position: POINT });
    await noCall();
    await page.mouse.move(900, 5);
    await rest(300);
    await shot('muted');
    await page.click('[role="menuitem"]:has-text("Report")');
    await page.click('.report-category:has-text("Hate")');
    await page.mouse.move(5, 5);
    await rest(500);
    await shot('report');
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':97', theme: themes[0] }, async (app, { mine, start }) => {
    const row = (one) => `row ${one.name ?? one}`;
    const unread = (one) => `unread ${one.name}`;
    const right = async (one) => {
      const [x, y] = await app.place(row(one));
      await app.click([Math.round(x + POINT.x), Math.round(y + POINT.y)], 3);
    };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.place(row('Climbers'));

    const seen = async (theme) => {
      const shot = (what) => app.picture(join(out, `${what}-${theme}-native.png`));
      await app.place(unread(cat));
      await app.click('row Friends');
      await app.move([900, 40]);
      await rest(1200);
      await shot('rail');
      await right(ben);
      await app.place('Mute Conversation');
      await app.move([900, 40]);
      await rest(300);
      await shot('menu');
      await app.move('Mute Conversation');
      await app.place('For 3 hours');
      await rest(300);
      await shot('mutes');
      await app.key('Escape');
      await app.key('Escape');
      await app.gone('Mute Conversation');
      await right(dan);
      await app.place('Unmute Conversation');
      await app.move([900, 40]);
      await rest(300);
      await shot('muted');
      await app.click('Report');
      await app.click('hate');
      await app.move([5, 40]);
      await rest(500);
      await shot('report');
      await app.click('cancel');
      await app.gone('dialog');
    };
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      // Both at once: nobody writes anything meanwhile.
      await Promise.all([drawn(theme), seen(theme)]);
      for (const [what, part] of Object.entries(PARTS)) {
        const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
        execFileSync('mogrify', ['-crop', `${part.width}x${part.height}+${part.x}+${part.y + 32}`, '+repage', native]);
        console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (process.argv.includes('--pictures')) return;
    // Not in a chat, where all of it would be read.
    await page.goto(`${WEB}/dm/friends`);

    const settings = async (kind, one) => (await asked(page, 'GET', 'conversation-settings')).find((it) => it.kind === kind && it.target === String(one)) ?? {};
    const pick = async (one, ...items) => {
      await right(one);
      for (const item of items) { await app.place(item); await rest(200); await app.click(item); }
      await app.gone(items.at(-1));
    };
    const above = async (one, other) => (await app.place(row(one)))[1] < (await app.place(row(other)))[1];
    await pick(dan, 'Pin Conversation');
    await until('dan to be first', () => above(dan, ben));
    if ((await settings('dm', dan.id)).pinned_at == null) throw new Error('Not so: the server knows that');
    await pick(dan, 'Unpin Conversation');
    await until('dan to be last', () => above(ben, dan));
    await pick(dan, 'Unmute Conversation');
    if ((await settings('dm', dan.id)).muted) throw new Error('Not so: the server knows that');
    await app.place(unread(dan));
    ok('pinned, and not any more; what is not muted any more is on the rail');
    await pick(ben, 'Mute Conversation', 'For 3 hours');
    await app.gone(unread(ben));
    const until3 = (await settings('dm', ben.id)).mute_until - Date.now() / 1000;
    if (Math.abs(until3 - 3 * 3600) > 60) throw new Error(`Not so: muted for three hours (${until3})`);
    await pick(ben, 'Unmute Conversation');
    await app.place(unread(ben));
    ok('muted for a while, and not any more');

    await pick(ben, 'Mark As Read');
    await app.gone(unread(ben));
    await until('the server to know that it was read', async () => !(await asked(page, 'GET', 'dm-get-unread')).some((it) => it.from_user_id === Number(ben.id)));
    await pick('Climbers', 'Mark As Read');
    await app.click(unread(dan));
    await app.place('message-box');
    await app.gone(unread(dan));
    ok('marked as read without opening it; pressed on the rail, one opens');
    await app.click('row Friends');
    await rest(300);
    await pick(cat, 'Copy User ID');
    await until('the id', () => { try { return clipboard(app.display) === String(cat.id); } catch { return false; } });
    ok('their id is copied');

    const blocked = async () => (await asked(page, 'GET', 'blocks')).blocked.map(String);
    await right(cat);
    await app.click('Block');
    await app.place('dialog');
    await rest(300);
    if ((await blocked()).length) throw new Error('Not so: it asks first');
    await app.click('confirm');
    await app.gone('dialog');
    if (!(await blocked()).includes(String(cat.id))) throw new Error('Not so: the server knows that');
    await pick(cat, 'Unblock');
    if ((await blocked()).length) throw new Error('Not so: blocked no more');
    ok('blocked after asking, and at once not any more');

    // With the keyboard: the second of what may be wrong.
    await right(cat);
    await app.click('Report');
    await app.place('dialog');
    await rest(300);
    for (const key of ['Tab', 'Down', 'Tab']) await app.key(key);
    await app.type('She goes on');
    await app.click('also-block');
    await app.click('send');
    await app.place('done');
    await app.click('done');
    await app.gone('dialog');
    if (!(await blocked()).includes(String(cat.id))) throw new Error('Not so: blocked as well');
    const told = JSON.stringify(await asked(admin.page, 'GET', 'admin/reports'));
    for (const word of ['harassment', 'She goes on']) if (!told.includes(word)) throw new Error(`Not so: ${word} got there: ${told}`);
    ok('somebody is reported, with the keyboard, and blocked');

    await app.click(row(ben));
    await app.place('message-box');
    await rest(800);
    for (const [message, shares] of [['Two', false], ['One', true]]) {
      const [x, y] = await app.place('message-box');
      await app.click([Math.round(x + 60), Math.round(y - (message === 'Two' ? 45 : 70))], 3);
      await app.click('Report Message');
      await app.click('spam');
      if (shares) await app.click('share');
      await rest(300);
      await app.picture(join(out, `message-${shares ? 'shared' : 'not'}.png`));
      await app.click('send');
      await app.click('done');
      await app.gone('dialog');
      const all = JSON.stringify(await asked(admin.page, 'GET', 'admin/reports'));
      if (all.includes(`"${message}"`) !== shares) throw new Error(`Not so: what it says goes along only if it was ticked: ${all}`);
    }
    ok('a message is reported, with what it says only if that is ticked');
  });
} finally {
  await today.close();
}
