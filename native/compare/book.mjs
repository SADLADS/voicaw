// The reader of a book, in the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive --bins --examples and env.sh
//   node compare/book.mjs <folder for pictures> [themes, or all] [--pictures: only those | --does: none]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { epub, xhtml } from '../../client/src/test/epubFixture.js';
import { BARS, SIZE, clipboard, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const sharp = createRequire(new URL('../../server/package.json', import.meta.url))('sharp');
const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-book-'));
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
const programs = mkdtempSync(join(tmpdir(), 'voicaw-book-programs-'));
const links = join(programs, 'links');
writeFileSync(join(programs, 'xdg-open'), `#!/bin/sh\nprintf '%s\\n' "$1" >> '${links}'\n`);
chmodSync(join(programs, 'xdg-open'), 0o755);
process.env.PATH = `${programs}${delimiter}${process.env.PATH}`;

const PNG = await sharp(Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="600" height="300"><rect width="600" height="300" fill="#246"/><circle cx="300" cy="150" r="90" fill="#fc6"/></svg>')).png().toBuffer();
const MOVES = execFileSync('convert', ['-size', '120x60', '-delay', '40', '-loop', '0', 'xc:#cc2222', 'xc:#2222cc', 'gif:-']);
const ART = '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 400 100"><rect width="400" height="100" rx="12" fill="#363"/><circle cx="60" cy="50" r="30" fill="#fff"/><image x="300" y="10" width="80" height="80" xlink:href="harbour.png"/></svg>';
const SAID = 'The rain had stopped by the time the ferry reached the island, and the harbour lights came on one after another along the quay.';
const filler = (n) => Array.from({ length: n }, (_, i) => `<p>Paragraph ${i + 1}. ${SAID}</p>`).join('');
const head = '<link rel="stylesheet" href="style.css"/>';
const book = Buffer.from(await (await epub({
  files: {
    'nav.xhtml': xhtml('<nav epub:type="toc"><h1>Contents</h1><ol><li><a href="ch1.xhtml">The Ferry</a></li><li><a href="ch2.xhtml">The Island</a><ol><li><a href="ch2.xhtml#lighthouse">The Lighthouse</a></li></ol></li><li><span>Part two</span><ol><li><a href="ch3.xhtml">Everything else</a></li></ol></li></ol></nav>'),
    'style.css': 'h1 { font-family: serif; text-align: center } .prose p { text-indent: 1.5em; margin: 0; text-align: justify } .note { border: 1px solid; padding: 0.5em 1em; margin: 1em 2em } .right { text-align: right } td, th { border: 1px solid; padding: 4px 8px } table { border-collapse: collapse }',
    'ch1.xhtml': xhtml(`<div class="prose"><h1>The Ferry</h1><p>Skip to <a href="ch2.xhtml#lighthouse">the lighthouse</a>, or see <a href="https://example.com/there">the web</a>.</p><p>Copied <b>words</b> here.</p>${filler(3)}<p><img src="images/harbour.png" alt="The harbour"/></p>${filler(40)}</div>`, head),
    'ch2.xhtml': xhtml(`<div class="prose"><h1>The Island</h1>${filler(40)}<h2 id="lighthouse"><a href="ch1.xhtml">The Lighthouse</a></h2>${filler(30)}</div>`, head),
    'ch3.xhtml': xhtml(`<h1>Everything</h1>
      <p>Some <b>bold</b>, <i>italic</i>, <u>underlined</u>, <s>struck</s>, <code>code</code>, <small>small</small>, H<sub>2</sub>O and x<sup>2</sup>.</p>
      <ul><li>One</li><li>Two<ul><li>Inside</li></ul></li></ul><ol start="9"><li>Nine</li><li>Ten</li></ol>
      <blockquote><p>What somebody said, on lines that are further in than the others are, so that it is seen that it is.</p></blockquote>
      <div class="note"><p>In a frame.</p><p class="right">On the right.</p></div>
      <table><tr><th>Harbour</th><th>Lights</th><th>What is said of it</th></tr><tr><td rowspan="2">North</td><td>12</td><td>${SAID}</td></tr><tr><td>7</td><td>Quiet.</td></tr></table>
      <pre>one\n  two   three</pre><hr/>
      <figure><img src="images/art.svg" alt="Art"/><figcaption>A drawing</figcaption></figure>
      <p><img src="images/moves.gif" alt="Moves"/></p><dl><dt>Quay</dt><dd>Where ships lie.</dd></dl>`, head),
    'images/harbour.png': new Uint8Array(PNG),
    'images/moves.gif': new Uint8Array(MOVES),
    'images/art.svg': ART,
  },
  properties: { 'nav.xhtml': 'nav' },
  spine: ['c', 'd', 'e'],
})).arrayBuffer());
const files = {
  'ferry.epub': book,
  'broken.epub': Buffer.from('not really a book'),
  // The store loses it.
  'gone.epub': Buffer.from(book),
};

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
    await chooser.setFiles({ name, mimeType: 'application/epub+zip', buffer });
    await page.waitForFunction((name) => document.querySelector('.attachment-tray')?.textContent.includes(name), name);
    await send(page, `Here is ${name}`);
    await page.waitForFunction((said) => [...document.querySelectorAll('[data-msg-id]')].some((one) => one.textContent.includes(said) && /^\d+$/.test(one.dataset.msgId)), `Here is ${name}`);
  }
  for (const url of put) await fetch(url, { method: 'PUT', body: 'nothing' });

  const PARTS = ['open', 'contents', 'all', 'end', 'broken', 'gone'];
  const shown = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/dm/${ben.id}`);
    const shot = async (what) => { await page.mouse.move(AWAY[0], AWAY[1] - BAR); await rest(900); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) }); };
    const at = (n) => page.waitForFunction((words) => document.querySelector('.epub-reader-progress')?.textContent === words, `Chapter ${n} of 3`);
    await page.click('[aria-label="Read ferry.epub"]');
    await at(1);
    await shot('open');
    await page.click('.epub-reader-toolbar [aria-label="Contents"]');
    await shot('contents');
    await page.click('.epub-reader-contents >> text=Everything else');
    await at(3);
    await shot('all');
    await page.keyboard.press('End');
    await shot('end');
    await page.keyboard.press('Escape');
    for (const what of ['broken', 'gone']) {
      await page.waitForSelector('.epub-reader', { state: 'detached' });
      await page.click(`[aria-label="Read ${what}.epub"]`);
      await page.waitForSelector('.epub-reader-error');
      await shot(what);
      await page.keyboard.press('Escape');
    }
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':99', theme: themes[0] ?? 'dark' }, async (first, { mine, start }) => {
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
      await app.place('read gone.epub');
      await rest(1200);
    };
    const open = async (name) => { await app.click(`read ${name}`); await app.place('book-reader'); };
    const closed = () => app.gone('book-reader');
    // What's under the page is always somewhere: seen once it's scrolled to.
    const at = (n) => until(`the end of chapter ${n}`, async () => app.has(`at Chapter ${n} of 3`) && (await app.place(`at Chapter ${n} of 3`))[1] < SIZE.height);

    const seen = async (theme) => {
      const shot = async (what) => {
        await app.move(AWAY);
        await rest(900);
        const path = join(out, `${what}-${theme}-native.png`);
        await app.picture(path);
        execFileSync('mogrify', ['-crop', `${SIZE.width}x${SIZE.height - BAR}+0+${BAR}`, '+repage', path]);
      };
      await inChat();
      await open('ferry.epub');
      await app.place('link the lighthouse');
      await shot('open');
      await app.click('contents');
      await shot('contents');
      await app.click('heading Everything else');
      await app.gone('contents-panel');
      await app.gone('link the lighthouse');
      await shot('all');
      await app.key('End');
      await at(3);
      await shot('end');
      await app.key('Escape');
      for (const what of ['broken', 'gone']) {
        await closed();
        await open(`${what}.epub`);
        await app.place('failed');
        await shot(what);
        await app.key('Escape');
      }
    };
    for (const theme of themes) {
      // Where it was left is another one's place now.
      for (const kept of readdirSync(join(mine.home, 'voicaw'))) if (/reading/.test(kept)) rmSync(join(mine.home, 'voicaw', kept));
      await page.evaluate(() => Object.keys(localStorage).filter((key) => /epub|reader/i.test(key)).forEach((key) => localStorage.removeItem(key)));
      mine.wear(theme);
      app = await start();
      await Promise.all([shown(theme), seen(theme)]);
      for (const what of PARTS) console.log(`  ${what} ${theme}: ${sideBySide(...['-native', '-today', ''].map((which) => join(out, `${what}-${theme}${which}.png`))).toFixed(2)} % differs`);
    }
    if (process.argv.includes('--pictures')) return;

    mine.wear('dark');
    app = await start();
    await inChat();
    await open('ferry.epub');
    const near = async (name) => {
      const [, y] = await app.place(name);
      return y > BAR + 40 && y < BAR + 220;
    };
    await app.click('link the web');
    await until('the link to open', () => existsSync(links) && readFileSync(links, 'utf8') === 'https://example.com/there\n');
    await app.click('link the lighthouse');
    check(await near('link The Lighthouse'), 'the lighthouse is at the top');
    await app.click('link The Lighthouse');
    await app.place('link the lighthouse');
    ok('a link leads to the web, to a place in another chapter, and to its start');

    await app.click('contents');
    await app.click('heading The Lighthouse');
    await app.gone('contents-panel');
    check(await near('link The Lighthouse'), 'its contents lead there too');
    await app.click('contents');
    await app.click('close-contents');
    await app.gone('contents-panel');
    await app.click('contents');
    await app.key('Escape');
    await app.gone('contents-panel');
    await app.place('book-reader');
    ok('its contents lead into its chapters, and are closed again');

    await app.key('End');
    await at(2);
    await app.click('next');
    await rest(700);
    await app.key('End');
    await at(3);
    await app.click('next');
    await rest(300);
    await at(3);
    await app.click('previous');
    await app.gone('at Chapter 3 of 3');
    await app.key('Left');
    const [, top] = await app.place('link the lighthouse');
    await app.key('Down');
    await until('it to go down', async () => Math.abs((await app.place('link the lighthouse'))[1] - top + 60) < 1);
    await app.key('Up');
    await until('it to go up', async () => Math.abs((await app.place('link the lighthouse'))[1] - top) < 1);
    await app.key('space');
    await app.gone('link the lighthouse');
    await app.key('shift+space');
    await app.place('link the lighthouse');
    await app.key('Next');
    await app.gone('link the lighthouse');
    await app.key('Prior');
    await app.place('link the lighthouse');
    await app.key('End');
    await at(1);
    await app.key('Home');
    await app.place('link the lighthouse');
    // Round from the bar: the links that are seen, then what's under the page, which is gone to.
    await app.click('contents');
    await app.click('close-contents');
    await app.gone('contents-panel');
    await app.click('bigger');
    await app.click('smaller');
    for (let n = 0; n < 5; n += 1) await app.key('Tab');
    await at(1);
    await app.key('Home');
    await app.place('link the lighthouse');
    ok('the keys and the buttons go through a chapter, and from one to the next');

    const [, , wide] = await app.place('link the lighthouse');
    await app.click('bigger');
    await until('it to be bigger', async () => (await app.place('link the lighthouse'))[2] > wide);
    await app.click('smaller');
    await until('it to be as it was', async () => (await app.place('link the lighthouse'))[2] === wide);
    await app.click('contents');
    await app.click('heading The Lighthouse');
    await near('link The Lighthouse');
    await app.click('bigger');
    await app.click('bigger');
    await rest(700);
    check(await near('link The Lighthouse'), 'what is read stays when its text is made bigger');
    await app.click('smaller');
    await app.click('smaller');
    ok('its text is made bigger and smaller, and what is read stays');

    await app.click('contents');
    await app.click('heading The Ferry');
    const [x, y, , high] = await app.place('link the lighthouse');
    const line = [x, y + high * 1.5];
    const said = () => { try { return clipboard(app.display); } catch { return ''; } };
    const copied = async (wanted) => {
      await app.key('ctrl+c');
      await until(`"${wanted}" to be copied`, () => said() === wanted);
    };
    await app.tripleClick(line);
    await copied('Copied words here.');
    await app.drag([line[0], line[1]], [line[0] + 500, line[1] + high], 100);
    await app.key('ctrl+c');
    await until('two lines to be copied', () => /here\.\nParagraph 1\. The rain/.test(said()));
    // Selecting may start on a link, which doesn't lead anywhere then.
    await app.drag([x + 10, y + high / 2], [x + 200, y + high / 2], 100);
    await rest(300);
    await app.place('link the lighthouse');
    ok('what is selected is copied, over several paragraphs too');

    await app.key('Next');
    await app.key('Next');
    await app.wheel([500, 400], 2);
    await rest(900);
    await app.move(AWAY);
    await app.picture(join(out, 'left.png'));
    await app.key('Escape');
    await closed();
    const back = async (which) => {
      await open('ferry.epub');
      await rest(1500);
      await app.move(AWAY);
      await app.picture(join(out, `${which}.png`));
      const differs = sideBySide(join(out, 'left.png'), join(out, `${which}.png`), join(out, `left-${which}.png`));
      check(differs < 3, `it opens where it was left (${differs} % differs)`);
    };
    await back('back');
    app = await start();
    await inChat();
    await back('restarted');
    ok('it opens where it was left, and after a restart');

    await app.click('contents');
    await app.click('heading Everything else');
    await rest(500);
    await app.key('End');
    await app.place('picture Moves');
    const shades = new Set();
    await until('it to move', async () => {
      const [left, up] = await app.place('picture Moves');
      const path = join(out, 'moves.png');
      await app.picture(path);
      shades.add(execFileSync('convert', [path, '-format', `%[pixel:p{${Math.round(left) + 20},${Math.round(up) + 20}}]`, 'info:'], { encoding: 'utf8' }));
      return shades.size > 1;
    });
    ok('a picture that moves does');

    await app.click('close-book');
    await closed();
    // The mouse's own button for going back.
    await open('ferry.epub');
    await app.click([500, 400], 8);
    await closed();
    await app.place('read ferry.epub');
    ok('it is closed by its button, and by going back');
  });
} finally {
  await today.close();
  rmSync(programs, { recursive: true, force: true });
}
console.log(`Pictures in ${out}`);
