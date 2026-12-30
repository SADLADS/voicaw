// What was just saved, and what can be done with it, in the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive --bins
//   node compare/saved.mjs <folder for pictures> [themes, or all] [--pictures: only those | --does: none]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { desktop, used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-saved-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const given = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = process.argv.includes('--does') ? [] : given[0] === 'all' ? THEMES : given.length ? given : ['dark', 'light'];
const BAR = 32;
const PART = { x: SIZE.width - 380, y: BAR, width: 380, height: 290 };
const AWAY = [400, 500];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

// What opens files only says which, and can't open what's called so.
const folder = join(mkdtempSync(join(tmpdir(), 'voicaw-saved-to-')), 'Downloads');
mkdirSync(folder);
const programs = mkdtempSync(join(tmpdir(), 'voicaw-programs-'));
const opened = join(programs, 'opened');
writeFileSync(opened, '');
writeFileSync(join(programs, 'xdg-open'), `#!/bin/sh\ncase "$1" in *unknown*) exit 3;; esac\nprintf '%s\\n' "$1" >> '${opened}'\ncase "$1" in *stays*) exec sleep 20;; esac\n`);
chmodSync(join(programs, 'xdg-open'), 0o755);
process.env.PATH = `${programs}${delimiter}${process.env.PATH}`;
process.env.WORDS = '1';

/** As much of the desktop app as today's page needs to show it. */
function bridge() {
  const on = () => () => () => {};
  const none = async () => ({});
  window.voicawDesktop = {
    platform: 'linux', getInfo: async () => ({ version: '0.1.0', packaged: false }), notify: () => {}, setUnread: () => {},
    getSettings: async () => ({ shortcuts: {} }), updateSettings: async () => ({ settings: {}, failedShortcuts: [] }), checkForUpdates: async () => 'unsupported',
    getWindowState: async () => ({ maximized: false, fullScreen: false, focused: true }), windowAction: () => {},
    downloads: { open: async () => 'missing', showInFolder: none, remove: none },
    onDownload: (told) => { window.saves = told; return () => {}; },
    onWindowState: on(), onNavigate: on(), onShortcut: on(), onUpdateReady: on(), onUpdateProgress: on(),
  };
}

const portal = await desktop();
const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');
try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const { page } = ann;
  await page.setViewportSize({ width: SIZE.width, height: SIZE.height - BAR });
  await openChat(page, ben.id);
  const picture = join(out, 'sky.png');
  execFileSync('convert', ['-size', '300x200', 'gradient:#3366cc-#ffdd44', picture]);
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.click('.attach-button').then(() => page.click('text=Upload a file'))]);
  await chooser.setFiles(picture);
  await send(page, 'The sky');
  await page.waitForFunction(() => { const one = document.querySelector('[data-msg-id] img.attachment-media'); return one?.complete && /^\d+$/.test(one.closest('[data-msg-id]').dataset.msgId); });
  const box = await page.locator('img.attachment-media').boundingBox();
  const sky = [box.x + box.width / 2, BAR + box.y + box.height / 2];

  await page.addInitScript(bridge);
  await page.setViewportSize(SIZE);
  const LONG = `${'a-very-long-name-'.repeat(6)}.png`;
  const shown = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/dm/${ben.id}`);
    await page.waitForSelector('img.attachment-media');
    const shot = async (what) => {
      await rest(500);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PART });
    };
    await page.evaluate((names) => names.forEach((name, id) => window.saves({ id, name, folder: 'Downloads' })), ['sky.png', LONG]);
    await page.mouse.move(...AWAY);
    await shot('two');
    await page.click('.downloads-popup-open >> nth=1');
    await page.waitForSelector('.downloads-popup-error');
    await page.evaluate(() => document.activeElement.blur());
    await page.hover('.downloads-popup-delete >> nth=1');
    await shot('gone');
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':99', theme: themes[0] ?? 'dark', bus: portal.address }, async (first, { mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const inChat = async () => {
      await app.place(`row ${ben.name}`);
      await rest(700);
      await app.click(`row ${ben.name}`);
      await app.click('message-box');
      await rest(1200);
    };
    await app.place(`row ${ben.name}`);
    const saves = async (name) => {
      const asked = portal.said.length;
      await app.click(sky, 3);
      await app.click('Save Image');
      await until('where to', () => portal.said.length === asked + 2);
      portal.answer(name && join(folder, name));
      if (name) await until('it to be saved', () => existsSync(join(folder, name)));
      return portal.said.slice(asked);
    };
    const native = (what, theme) => join(out, `${what}-${theme}-native.png`);
    const seen = async (theme) => {
      const shot = async (what) => { await rest(500); await app.picture(native(what, theme)); };
      await inChat();
      await saves('sky.png');
      await app.place('saved');
      await saves(LONG);
      await app.move(AWAY);
      await shot('two');
      // The upper one's are found by the name; the lower one's are under them.
      rmSync(join(folder, LONG));
      rmSync(join(folder, 'sky.png'));
      const [x, y, wide, high] = await app.place('saved');
      const lower = (across) => [x + across, y + high - 27];
      await app.click(lower(50));
      await rest(300);
      await app.move(lower(275));
      await shot('gone');
      await app.click('close-saved');
      await app.gone('saved');
    };
    for (const theme of themes) {
      mine.wear(theme);
      app = await start();
      await Promise.all([shown(theme), seen(theme)]);
      for (const what of ['two', 'gone']) {
        execFileSync('mogrify', ['-crop', `${PART.width}x${PART.height}+${PART.x}+${PART.y}`, '+repage', native(what, theme)]);
        console.log(`  ${what} ${theme}: ${sideBySide(native(what, theme), join(out, `${what}-${theme}-today.png`), join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (process.argv.includes('--pictures')) return;
    if (!themes.length) await inChat();

    const words = await saves('');
    check(words.join() === 'called Save,sky.png', `the dialog says ${words}`);
    await rest(400);
    check(!app.has('saved'), 'something is said though nothing was saved');
    ok('nothing is said if they would rather not, and the dialog has words of the app\'s');
    const last = () => portal.said.at(-1);

    await app.click('message-box');
    await saves('one.png');
    await app.place('saved');
    await app.click('show-in-folder');
    await until('its folder', () => last() === `shows ${join(folder, 'one.png')}`);
    check(app.has('saved'), 'it goes when its folder is shown');
    await app.click('open-file');
    await until('it to be opened', () => readFileSync(opened, 'utf8').trim() === join(folder, 'one.png'));
    await app.gone('saved');
    ok('its folder is shown, and it is opened, and then it is gone from there');

    await saves('stays.png');
    await app.click('open-file');
    await app.gone('saved');
    ok('one whose program stays open is gone from there too');

    await saves('program.sh');
    await app.click('open-file');
    await until('its folder', () => last() === `shows ${join(folder, 'program.sh')}`);
    check(!readFileSync(opened, 'utf8').includes('program'), 'a program was run');
    ok('a program is only shown');
    await saves('unknown.zzz');
    await app.click('open-file');
    await rest(500);
    check(app.has('saved') && !readFileSync(opened, 'utf8').includes('unknown'), 'what nothing opens was opened');
    await app.move(AWAY);
    await app.picture(join(out, 'unknown.png'));
    await app.click('delete-file');
    await app.gone('saved');
    check(last() === `bins ${join(folder, 'unknown.zzz')}`, 'it is not in the bin');
    await saves('keep.png');
    await app.click('delete-file');
    await app.gone('saved');
    check(!existsSync(join(folder, 'keep.png')), 'it is still there');
    ok('it goes to the bin, and for good where there is none');

    // How long it stays.
    await saves('late.png');
    await app.place('saved');
    await app.click('message-box');
    await app.type('Still writing');
    const [x, y] = await app.place('saved');
    await app.move([x + 60, y + 60]);
    await rest(8600);
    check(app.has('saved'), 'it goes under the pointer');
    const left = Date.now();
    await app.move(AWAY);
    await until('it to go', () => !app.has('saved'), 11000);
    const stayed = Date.now() - left;
    check(stayed > 7000 && stayed < 10000, `it goes after ${stayed} ms`);
    ok('it goes after eight seconds, but not under the pointer');
    await saves('keys.png');
    await app.place('saved');
    await app.move(AWAY);
    await app.click('message-box');
    for (let n = 0; n < 4; n++) await app.key('Tab');
    await rest(8600);
    await app.picture(join(out, 'keys.png'));
    check(app.has('saved'), 'it goes though the keyboard is on it');
    await app.key('Return');
    await app.gone('saved');
    ok('nor while the keyboard is on it');
    for (const name of ['1.png', '2.png', '3.png', '4.png']) await saves(name);
    await app.move(AWAY);
    await rest(400);
    await app.picture(join(out, 'most.png'));
    await app.click('close-saved');
    await app.gone('saved');
    ok('at most three are there, and × closes it');
  });
} finally {
  await today.close();
  await portal.close();
}
console.log(`Pictures in ${out}`);
