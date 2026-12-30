// The safety number of a chat with somebody, with the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive --bins
//   node compare/safety.mjs <folder for pictures> [themes, or all] [--pictures: only those]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide } from './drive.mjs';
import { used } from './computer.mjs';
import { startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-safety-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const given = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = given[0] === 'all' ? THEMES : given.length ? given : ['dark', 'light'];
/** The page beside the list, in the window under its title bar. */
const PART = { x: 340, y: 0, width: SIZE.width - 340, height: SIZE.height - 32 };
/** Where the pointer is out of the way. */
const AWAY = [350, 300];
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');

try {
  const [ann, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben, cat);
  const { page } = ann;
  await openChat(page, cat.id);
  await send(page, 'Hello cat');
  await openChat(page, ben.id);
  await send(page, 'Hello ben');
  await page.setViewportSize({ width: SIZE.width, height: PART.height });
  await Promise.all([ann, ben].map((one) => one.page.evaluate(() => localStorage.setItem('privacy', JSON.stringify({ safetyNumbers: true })))));
  const numberOf = async (page) => {
    await page.waitForFunction(() => document.querySelectorAll('.safety-number span').length === 12);
    return (await page.locator('.safety-number span').allTextContents()).join(' ');
  };
  // Its call isn't there yet.
  const hides = '.chat-recipient-header .chat-call-button:not(.pins-button) { display: none !important; } .pins-button { margin-left: auto !important; }';
  /** Today's, in this theme: the page, the number, and once it's verified. */
  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.reload();
    await page.addStyleTag({ content: hides });
    await page.waitForSelector('.message-scroller :text("Hello ben")');
    const shot = async (what) => {
      await page.mouse.move(...AWAY);
      await rest(500);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PART });
    };
    await page.waitForSelector('.key-status-badge.trusted');
    await shot('badge');
    await page.click('.key-status-badge');
    const number = await numberOf(page);
    await shot('number');
    await page.click('.safety-number-actions .btn-success');
    await page.waitForSelector('.key-status-badge.verified');
    await shot('verified');
    await page.click('.safety-number-actions .btn:not(:last-child)');
    await page.waitForSelector('.key-status-badge.trusted');
    return number;
  };

  const shows = { privacy: { safety_numbers: true } };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96', theme: themes[0] }, async (first, { mine, start }) => {
    let app = first;
    const opens = async (one) => {
      // Until every chat's there, they move.
      await app.place(`row ${cat.name}`);
      await rest(700);
      await app.click(`row ${one.name}`);
      // It may be open already: then the row keeps the keyboard.
      await app.click('message-box');
    };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await opens(ben);
    await rest(500);
    if (app.has('not-verified')) throw new Error('Not so: only those who want it see it');
    ok('nothing of it unless it is wanted');

    const native = (what, theme) => join(out, `${what}-${theme}-native.png`);
    const seen = async (theme) => {
      const shot = async (what) => {
        await app.move([AWAY[0], AWAY[1] + 32]);
        await rest(700);
        await app.picture(native(what, theme));
      };
      await opens(ben);
      await app.place('not-verified');
      await shot('badge');
      await app.click('not-verified');
      await app.place('safety-number');
      await shot('number');
      await app.click('verify');
      await app.place('verified');
      await shot('verified');
      await app.click('verify');
      await app.place('not-verified');
    };
    let number;
    for (const theme of themes) {
      mine.wear(theme, shows);
      app = await start();
      [number] = await Promise.all([drawn(theme), seen(theme)]);
      for (const what of ['badge', 'number', 'verified']) {
        execFileSync('mogrify', ['-crop', `${PART.width}x${PART.height}+${PART.x}+${PART.y + 32}`, '+repage', native(what, theme)]);
        console.log(`  ${what} ${theme}: ${sideBySide(native(what, theme), join(out, `${what}-${theme}-today.png`), join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (process.argv.includes('--pictures')) return;

    await openChat(ben.page, ann.id);
    await ben.page.click('.key-status-badge');
    if (await numberOf(ben.page) !== number) throw new Error("Not so: today's two sides see another number");
    for (const [at, group] of number.split(' ').entries()) await app.place(`number ${at} ${group}`);
    ok('the same number as the other one sees');

    await app.click('verify');
    await app.place('verified');
    await app.key('Escape');
    await app.gone('dialog');
    await rest(300);
    await app.type('Compared');
    await app.key('Return');
    await ben.page.waitForSelector('.message-scroller :text("Compared")');
    ok('closed with Escape, and the keyboard is in the message box again');
    await app.click(`row ${cat.name}`);
    await app.place('not-verified');
    ok('it is only of that one');
    app = await start();
    await opens(ben);
    await app.place('verified');
    ok('and it is still so when the app is started again');
    await app.click('verified');
    await app.place('safety-number');
    await app.click('verify');
    await app.place('not-verified');
    await app.click('close-number');
    await app.gone('dialog');
    app = await start();
    await opens(ben);
    await app.place('not-verified');
    ok('taken back, for good as well');
  });
} finally {
  await today.close();
}
console.log(`Pictures in ${out}`);
