// A chat's pinned messages, with the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive
//   node compare/pins.mjs <folder for pictures> [themes, or all] [--pictures]
// --pictures: only those. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-pins-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar, what's compared. */
const PART = { x: 600, y: 0, width: SIZE.width - 600, height: HEIGHT };
const AWAY = [200, 420];
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

const LONG = Array.from({ length: 16 }, (_, at) => `Line ${at + 1} of what to bring`).join('\n');
const POLL = `poll:v1:${JSON.stringify({ q: 'Lunch?', multi: false, open: false, r: 'rrrrrrr1', o: [{ id: 'aaaaaaa1', t: 'Pizza', e: '🍕' }, { id: 'aaaaaaa2', t: 'Soup' }] })}`;

const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');

try {
  const [me, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  const { page } = me;
  await makeFriends(me, ben, cat);
  await openChat(page, ben.id);
  await openChat(ben.page, me.id);
  const said = async (one, text) => {
    await one.page.click('#dm-input');
    await one.page.keyboard.insertText(text);
    await one.page.keyboard.press('Enter');
    await ben.page.waitForSelector(`.message-scroller :text("${text.startsWith('poll') ? 'Lunch?' : text.split('\n')[0].replaceAll('**', '').slice(0, 7)}")`);
  };
  await said(ben, 'Meet at the **north** gate');
  await said(me, LONG);
  await said(ben, POLL);
  for (let at = 0; at < 14; at += 1) await said(at % 2 ? me : ben, `Word ${at}`);
  /** As the server has them, the last pinned first. */
  const ids = await ben.page.$$eval('.message-scroller [data-msg-id]', (all) => [...new Set(all.map((one) => one.dataset.msgId))]);
  const pin = (id, method = 'PUT', kind = 'dm', by = ben) => by.page.evaluate(async ([id, method, kind]) => {
    const answer = await fetch(`/api/${kind}-messages/${id}/pin`, { method, headers: { 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid } });
    if (!answer.ok) throw new Error(`${answer.status} ${await answer.text()}`);
  }, [id, method, kind]);
  const pinned = () => ben.page.evaluate(async (id) => {
    const answer = await fetch(`/api/dm-pins/${id}`, { headers: { 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid } });
    return (await answer.json()).map((one) => String(one.id));
  }, me.id);
  const [gate, long, poll] = ids;
  for (const id of [poll, long, gate]) { await pin(id); await rest(1100); }
  if ((await pinned()).join() !== [gate, long, poll].join()) throw new Error(`Not so: pinned are ${await pinned()}`);
  // A group, and something of one's own, each with one that's pinned.
  const lastOf = async (text) => {
    await send(page, text);
    const said = page.locator('.message-scroller [data-msg-id]', { hasText: text }).last();
    await said.waitFor();
    // It has the server's id once it's there.
    await page.waitForFunction((text) => [...document.querySelectorAll('.message-scroller [data-msg-id]')].some((one) => one.textContent.includes(text) && Number(one.dataset.msgId) > 0), text);
    return said.getAttribute('data-msg-id');
  };
  await page.goto(`${WEB}/dm/friends`);
  await page.click('button[aria-label="New group"]');
  await page.fill('input[aria-label="Group name"]', 'Climbers');
  for (const one of [ben, cat]) await page.check(`.user-picker-row:has-text("${one.name}") input`);
  await page.click('button:has-text("Create Group")');
  await page.waitForURL('**/dm/g/**');
  await page.waitForSelector('#dm-input');
  const ropes = await lastOf('Bring ropes');
  await pin(ropes, 'PUT', 'group-dm', me);
  await page.goto(`${WEB}/dm/notes`);
  await page.waitForSelector('#dm-input');
  const milk = await lastOf('Buy milk');
  await pin(milk, 'PUT', 'dm', me);
  ok('a chat with three pinned messages, a group and notes with one');

  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  // Its call and search aren't there yet.
  const hides = '.chat-recipient-header .chat-call-button:not(.pins-button), .chat-recipient-header .guild-search { display: none !important; } .pins-button { margin-left: auto !important; }';
  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await openChat(page, ben.id);
    await page.reload();
    await page.addStyleTag({ content: hides });
    await page.waitForSelector('.message-scroller :text("Word 13")');
    // Until it's open, it closes them once more.
    await rest(1000);
    await page.click('.pins-button');
    await page.waitForSelector('.pinned-message .poll');
    await page.mouse.move(...AWAY);
    await rest(500);
    await page.screenshot({ path: join(out, `pins-${theme}-today.png`), clip: PART });
  };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96', theme: themes[0] }, async (app, { between, mine, start }) => {
    await app.place('name');
    await app.click('name');
    await app.type(me.name);
    await app.click('password');
    await app.type(me.password);
    await app.key('Return');
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      const native = join(out, `pins-${theme}-native.png`);
      const seen = async () => {
        // Until every chat's there, they move.
        await app.place('row Climbers');
        await rest(700);
        await app.click(`row ${ben.name}`);
        await app.place('message-box');
        await rest(700);
        await app.click('pins');
        await app.place(`message ${long}`);
        await app.move([AWAY[0], AWAY[1] + 32]);
        await rest(800);
        await app.picture(native);
      };
      await Promise.all([drawn(theme), seen()]);
      execFileSync('mogrify', ['-crop', `${PART.width}x${PART.height}+${PART.x}+${PART.y + 32}`, '+repage', native]);
      console.log(`  pins ${theme}: ${sideBySide(native, join(out, `pins-${theme}-today.png`), join(out, `pins-${theme}.png`)).toFixed(2)} % differs`);
    }
    if (process.argv.includes('--pictures')) return;

    await app.key('Escape');
    await app.gone('pins-panel');
    // The last notice's.
    await app.click([745, 627]);
    await app.place(`message ${long}`);
    ok('opened by a notice');
    await app.key('Escape');
    await app.gone('pins-panel');
    await app.click([555, 627]);
    await rest(700);
    await app.picture(join(out, 'noticed.png'));
    await app.click('pins');
    await app.place(`message ${gate}`);

    await app.click(`jump ${gate}`);
    await rest(700);
    await app.place('pins-panel');
    await app.picture(join(out, 'jumped.png'));
    ok('jumped to, and it stays open');

    await app.click(`unpin ${long}`);
    await app.gone(`message ${long}`);
    await until('one less at the server', async () => (await pinned()).join() === [gate, poll].join());
    await pin(poll, 'DELETE');
    await app.gone(`message ${poll}`);
    await pin(ids[4]);
    await app.place(`message ${ids[4]}`);
    ok('unpinned here and there, and pinned there');

    await app.key('Escape');
    await app.gone('pins-panel');
    await app.click('pins');
    await app.place('pins-panel');
    await app.click('pins');
    await app.gone('pins-panel');
    await app.click('pins');
    await app.place('pins-panel');
    await app.click(AWAY);
    await app.gone('pins-panel');
    await app.click('pins');
    await app.click('close-pins');
    await app.gone('pins-panel');
    ok('closed by Escape, its button, its ×, and a press elsewhere');

    for (const [row, id, name] of [['row Climbers', ropes, 'group'], ['row Notes', milk, 'notes']]) {
      await app.click(row);
      await rest(700);
      await app.click('pins');
      await app.place(`message ${id}`);
      await app.picture(join(out, `${name}.png`));
      await app.click(`unpin ${id}`);
      await app.place('no-pins');
      await app.key('Escape');
    }
    ok('those of a group and of notes');

    await app.click(`row ${ben.name}`);
    await rest(500);
    for (const id of await pinned()) await pin(id, 'DELETE');
    await app.click('pins');
    await app.place('no-pins');
    await app.key('Escape');
    ok('nothing pinned');

    await between.close();
    await app.click('pins');
    await app.place('trouble');
    await app.picture(join(out, 'trouble.png'));
    ok('without the server it says so');
  });
} finally {
  await today.close();
}
