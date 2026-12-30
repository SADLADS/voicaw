// The reader of a PDF, in the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive --bins, voicaw-pdf and env.sh
//   node compare/reading.mjs <folder for pictures> [themes, or all] [--pictures: only those | --does: none]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { makePdf } from '../../client/src/services/pdf/testPdfs.js';
import { BARS, SIZE, sideBySide, until } from './drive.mjs';
import { desktop, used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-reading-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const given = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = process.argv.includes('--does') ? [] : given[0] === 'all' ? THEMES : given.length ? given : ['dark', 'light'];
const BAR = 32;
const AWAY = [300, 700];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

// What opens links here only writes them down.
const programs = mkdtempSync(join(tmpdir(), 'voicaw-reading-programs-'));
const links = join(programs, 'links');
writeFileSync(join(programs, 'xdg-open'), `#!/bin/sh\nprintf '%s\\n' "$1" >> '${links}'\n`);
chmodSync(join(programs, 'xdg-open'), 0o755);
process.env.PATH = `${programs}${delimiter}${process.env.PATH}`;

const PAGES = 12;
const link = (from, to, where) => `<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [72 ${from} 300 ${to}] ${where} >>`;
const guide = Buffer.from(makePdf({
  pages: PAGES,
  outline: true,
  lines: ['The quick brown fox jumps over the lazy dog.', ...Array.from({ length: 20 }, (_, i) => `Line ${i + 1} of the guide, to fill the page.`)],
  // On the first line of the guide, and on the third. Page 7 is the object 4 + 2 * 6.
  extra: { annots: (page) => (page ? '' : `/Annots [${link(706, 722, '/A << /S /URI /URI (https://example.com/there) >>')} ${link(646, 662, '/Dest [16 0 R /XYZ 0 442 null]')}]`) },
}));
const files = {
  'guide.pdf': guide,
  'locked.pdf': readFileSync(new URL('../vectors/data/locked.pdf', import.meta.url)),
  'broken.pdf': Buffer.from('%PDF-1.7\nnot really one'),
  // The store loses it.
  'gone.pdf': Buffer.from(makePdf()),
};
const password = 'secret';

const portal = await desktop();
const today = await startToday(BARS);
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');
try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const { page } = ann;
  await page.setViewportSize({ width: SIZE.width, height: SIZE.height - BAR });
  await openChat(page, ben.id);
  const put = [];
  page.on('request', (request) => { if (request.method() === 'PUT') put.push(request.url().split('?')[0]); });
  for (const [name, buffer] of Object.entries(files)) {
    put.length = 0;
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.click('.attach-button').then(() => page.click('text=Upload a file'))]);
    await chooser.setFiles({ name, mimeType: 'application/pdf', buffer });
    await send(page, `Here is ${name}`);
    await page.waitForFunction((said) => [...document.querySelectorAll('[data-msg-id]')].some((one) => one.textContent.includes(said) && /^\d+$/.test(one.dataset.msgId)), `Here is ${name}`);
  }

  for (const url of put) await fetch(url, { method: 'PUT', body: 'nothing' });

  const PARTS = ['open', 'found', 'contents', 'locked', 'wrong', 'broken', 'gone'];
  const shown = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/dm/${ben.id}`);
    const shot = async (what) => { await page.mouse.move(AWAY[0], AWAY[1] - BAR); await rest(900); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) }); };
    const drawn = () => page.waitForFunction(() => [...document.querySelectorAll('.pdf-reader .page canvas')].some((one) => one.width > 0));
    const open = (name) => page.click(`[aria-label="Open ${name}"]`);
    await open('guide.pdf');
    await drawn();
    await shot('open');
    await page.keyboard.press('Control+f');
    await page.waitForFunction(() => document.activeElement.closest('.pdf-reader-find'));
    await page.keyboard.type('the');
    await rest(1500);
    await page.keyboard.press('Enter');
    await shot('found');
    await page.keyboard.press('Escape');
    await page.click('.pdf-reader-toolbar [aria-label="Contents"]');
    await shot('contents');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await page.waitForSelector('.pdf-reader', { state: 'detached' });
    await open('locked.pdf');
    await page.waitForSelector('.pdf-reader input[type="password"]');
    await shot('locked');
    await page.keyboard.type('nope');
    await page.keyboard.press('Enter');
    await page.waitForSelector('.pdf-reader [role="alert"]');
    await shot('wrong');
    await page.click('.pdf-reader >> text=Cancel');
    await page.waitForSelector('.pdf-reader', { state: 'detached' });
    await open('broken.pdf');
    await page.waitForSelector('.pdf-reader >> text=/open/i');
    await shot('broken');
    await page.click('.pdf-reader [aria-label="Close the PDF"]');
    await page.waitForSelector('.pdf-reader', { state: 'detached' });
    await open('gone.pdf');
    await page.waitForSelector('.pdf-reader-error');
    await shot('gone');
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':99', theme: themes[0] ?? 'dark', bus: portal.address }, async (first, { mine, start }) => {
    let app = first;
    const logIn = async () => {
      await app.place('name');
      await app.click('name');
      await app.type(ann.name);
      await app.click('password');
      await app.type(ann.password);
      await app.key('Return');
      await app.place(`row ${ben.name}`);
    };
    await logIn();
    const inChat = async () => {
      await app.place(`row ${ben.name}`);
      await rest(700);
      await app.click(`row ${ben.name}`);
      await app.place('read gone.pdf');
      await rest(1200);
    };
    const open = async (name) => { await app.click(`read ${name}`); await app.place('pdf-reader'); };
    const closed = () => app.gone('pdf-reader');

    const seen = async (theme) => {
      const shot = async (what) => {
        await app.move(AWAY);
        await rest(900);
        const path = join(out, `${what}-${theme}-native.png`);
        await app.picture(path);
        execFileSync('mogrify', ['-crop', `${SIZE.width}x${SIZE.height - BAR}+0+${BAR}`, '+repage', path]);
      };
      await inChat();
      await open('guide.pdf');
      await app.place('at page 1');
      await shot('open');
      await app.key('ctrl+f');
      await app.place('find-field');
      await app.type('the');
      await rest(1500);
      await app.key('Return');
      await shot('found');
      await app.key('Escape');
      await app.click('contents');
      await shot('contents');
      await app.key('Escape');
      await app.key('Escape');
      await closed();
      await open('locked.pdf');
      await app.place('pdf-password');
      await shot('locked');
      await app.type('nope');
      await app.key('Return');
      await app.place('trouble');
      await shot('wrong');
      await app.click('cancel');
      await closed();
      await open('broken.pdf');
      await app.place('failed');
      await shot('broken');
      await app.click('close-pdf');
      await closed();
      await open('gone.pdf');
      await app.place('failed');
      await shot('gone');
    };
    for (const theme of themes) {
      // Where it was left is another one's place now.
      for (const kept of readdirSync(join(mine.home, 'voicaw'))) if (/reading/.test(kept)) rmSync(join(mine.home, 'voicaw', kept));
      await page.evaluate(() => Object.keys(localStorage).filter((key) => /pdf|reader/i.test(key)).forEach((key) => localStorage.removeItem(key)));
      mine.wear(theme);
      app = await start();
      await Promise.all([shown(theme), seen(theme)]);
      for (const what of PARTS) console.log(`  ${what} ${theme}: ${sideBySide(...['-native', '-today', ''].map((which) => join(out, `${what}-${theme}${which}.png`))).toFixed(2)} % differs`);
    }
    if (process.argv.includes('--pictures')) return;

    mine.wear('dark');
    app = await start();
    await inChat();
    await open('guide.pdf');
    await app.place('at page 1');
    await app.click('at page 1');
    await app.type('5x');
    await app.place('at page 5');
    await app.key('Return');
    await app.click([200, 400]);
    await app.place('at page 5');
    await app.key('Right');
    await app.place('at page 6');
    await app.key('Prior');
    await app.place('at page 5');
    await app.key('End');
    await app.place(`at page ${PAGES}`);
    await app.key('Home');
    await app.place('at page 1');
    await app.click('at page 1');
    await app.type('99');
    await app.key('Return');
    await app.place(`at page ${PAGES}`);
    await app.click([200, 400]);
    await app.key('Home');
    ok('a page is gone to by its number, by the keys, and never beyond the last');

    await app.click('zoom-in');
    await rest(300);
    const zoomed = await until('how large it is', () => [...Array(500).keys()].map((n) => `zoom ${n}%`).find((name) => app.has(name)));
    await app.key('ctrl+0');
    await app.gone(zoomed);
    const auto = [...Array(500).keys()].map((n) => `zoom ${n}%`).find((name) => app.has(name));
    await app.click(auto);
    await app.click('Fit page');
    await app.gone('menu');
    await app.gone(auto);
    await app.click([...Array(500).keys()].map((n) => `zoom ${n}%`).find((name) => app.has(name)));
    await app.click('150%');
    await app.place('zoom 150%');
    await app.key('ctrl+equal');
    await app.place('zoom 180%');
    await app.click('zoom-out');
    await app.place('zoom 150%');
    await app.key('ctrl+minus');
    await app.place('zoom 125%');
    await app.wheel([500, 400], -1, 'ctrl');
    await app.gone('zoom 125%');
    await app.key('ctrl+equal');
    ok('it is made larger, by the keys, and as large as is picked');

    await app.key('ctrl+f');
    await app.type('guide');
    const at = async (n) => app.place(`found ${n} of ${20 * PAGES}`);
    await at(1);
    await app.key('Return');
    await at(2);
    await app.key('shift+Return');
    await at(1);
    await app.click('previous-match');
    await at(20 * PAGES);
    await app.place(`at page ${PAGES}`);
    await app.click('next-match');
    await at(1);
    await app.place('at page 1');
    await app.click('find-field');
    await app.key('ctrl+a');
    await app.type('nowhere in it');
    await app.place('found No matches');
    await app.click('empty-find');
    await app.place('found ');
    await app.type('fox');
    await app.place(`found 1 of ${PAGES}`);
    await app.key('Escape');
    await app.gone('find-field');
    ok('what is looked for is found on every page, round the end, and back');

    await app.click('contents');
    await app.click('heading Chapter 4');
    await app.gone('contents-panel');
    await app.place('at page 4');
    await app.click('contents');
    await app.click('close-contents');
    await app.gone('contents-panel');
    await app.click('contents');
    await app.key('Escape');
    await app.gone('contents-panel');
    await app.click('find');
    await app.click('close-find');
    await app.gone('find-field');
    await app.click([200, 400]);
    await app.key('Home');
    await app.place('at page 1');
    ok('its contents lead to their pages');

    await app.click('link 1 on 1');
    await until('the link to open', () => existsSync(links) && readFileSync(links, 'utf8') === 'https://example.com/there\n');
    await app.click('link 2 on 1');
    await app.place('at page 7');
    await app.key('Home');
    await app.place('at page 1');
    ok('a link leads to the web, or into it');

    // On the second line of the guide, between the two links.
    const [x, y, , high] = await app.place('link 1 on 1');
    const [, below] = await app.place('link 2 on 1');
    const line = [x + 14, (y + below + high) / 2];
    const copied = async (wanted) => {
      await app.key('ctrl+c');
      await app.key('ctrl+f');
      await app.key('ctrl+v');
      await until(`"${wanted}" to be found`, () => app.has(`found ${wanted}`));
      await app.key('Escape');
      await app.gone('find-field');
    };
    await app.doubleClick(line);
    await copied(`1 of ${20 * PAGES}`);
    await app.tripleClick(line);
    await copied(`1 of ${PAGES}`);
    await app.drag(line, [line[0] + 400, line[1]], 100);
    await copied(`1 of ${PAGES}`);
    await app.click(line);
    await app.click([line[0] + 400, line[1]], 1, 'shift');
    await copied(`1 of ${PAGES}`);
    ok('words, lines and what is dragged over are selected and copied');

    await app.key('ctrl+0');
    await app.click([200, 400]);
    await app.key('Home');
    await app.place('at page 1');
    for (let n = 0; n < 4; n += 1) await app.key('Next');
    await app.wheel([500, 400], 2);
    await app.place('at page 5');
    await rest(700);
    await app.picture(join(out, 'left.png'));
    await app.key('Escape');
    await closed();
    await open('guide.pdf');
    await app.place('at page 5');
    await rest(900);
    await app.picture(join(out, 'back.png'));
    const differs = sideBySide(join(out, 'left.png'), join(out, 'back.png'), join(out, 'left-back.png'));
    check(differs < 0.3, `it opens where it was left (${differs} % differs)`);
    app = await start();
    await inChat();
    await open('guide.pdf');
    await app.place('at page 5');
    ok('it opens where it was left, and after a restart');

    await app.click('save-pdf');
    await until('where to', () => portal.said.includes('guide.pdf'));
    const saved = join(out, 'saved.pdf');
    rmSync(saved, { force: true });
    portal.answer(saved);
    await until('it to be saved', () => existsSync(saved) && readFileSync(saved).equals(guide));
    ok('it is saved');
    await app.click('close-pdf');
    await closed();
    // The mouse's own button for going back.
    await open('guide.pdf');
    await app.click([500, 400], 8);
    await closed();
    await app.place('read guide.pdf');
    ok('it is closed by its button, and by going back');

    await open('locked.pdf');
    await app.place('pdf-password');
    await app.type('nope');
    await app.key('Return');
    await app.place('trouble');
    await app.type(password);
    await app.click('unlock');
    await app.place('at page 1');
    check(!readdirSync(join(mine.home, 'voicaw'), { recursive: true, withFileTypes: true }).some((one) => one.isFile() && readFileSync(join(one.parentPath, one.name)).includes(password)), 'its password is kept nowhere');
    await app.key('Escape');
    await closed();
    ok('a locked one opens with its password, which is not kept');

    await app.click('me');
    await app.click('log-out');
    await logIn();
    await inChat();
    await open('guide.pdf');
    await app.place('at page 1');
    ok('where it was is forgotten when they log out');
  });
} finally {
  await today.close();
  await portal.close();
  rmSync(programs, { recursive: true, force: true });
}
console.log(`Pictures in ${out}`);
