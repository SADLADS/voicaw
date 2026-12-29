// The messages of app/examples/messages.json in the native window, and in Chrome as today's app shows them (its own
// component, MessageList), with pictures and compact: node native/compare/messages.mjs <folder for the pictures> [themes, all six by default]
// (after: cargo build --features drive --example messages)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, startNative, until } from './drive.mjs';
import { page as html, todaysList } from './message.mjs';

const size = { width: 620, height: 900 };
const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const root = fileURLToPath(new URL('../..', import.meta.url));
const pointer = [400, 122];
const messages = JSON.parse(readFileSync(join(root, 'native/app/examples/messages.json'), 'utf8'));
const lists = await todaysList(messages);
const copies = new Map();
const clipboard = (display) => execFileSync('python3', ['-c', "import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.clipboard_get(type='UTF8_STRING'), end='')"], { env: { ...process.env, DISPLAY: display } }).toString();
const folder = mkdtempSync(join(tmpdir(), 'voicaw-messages-'));
const browser = await launchChrome(BARS);
try {
  const one = async ([theme, display, shown], index) => {
    const picture = (name) => join(out, `messages-${theme}-${display}-${name}.png`);
    const file = join(folder, `${theme}-${display}.html`);
    writeFileSync(file, html(theme, shown).replace('<html ', `<html data-message-display="${display}" `).replace('</style><body>', '#at { padding: 0 !important; }  .message-scroller { height: 900px; } </style><body>').replace('.dm-message-content { margin: 0; }', ''));
    const copied = {};
    let found;
    const top = new Promise((done) => { found = done; });
    const native = async () => {
      const app = await startNative({ program: 'examples/messages', args: [theme, display], size, display: `:${98 + index}` });
      // Over the second one: its time shows.
      try {
        await app.move([pointer[0], pointer[1] + (await top)]);
        await app.picture(picture('native'));
        await app.click([300, 98 + (await top)]);
        await app.key('ctrl+a');
        await app.key('ctrl+c');
        copied.ours = clipboard(app.display);
        if (theme === themes[0] && display === 'cozy') {
          const pressed = () => app.log().split('\n').filter((line) => line.startsWith('pressed')).join();
          // A picture, a name, "edited", then a time and a pin, which do nothing.
          for (const at of [[32, 86], [100, 74], [212, 203], [200, 75], [237, 204]]) await app.click([at[0], at[1] + (await top)]);
          await until('what was pressed', () => pressed() === 'pressed Author,pressed Author,pressed Versions');
        }
      } finally { await app.close(); }
    };
    const chrome = async () => {
      const page = await browser.newPage({ viewport: size });
      await page.goto(`file://${file}`);
      await page.evaluate(() => document.fonts.ready);
      // How much lower it is than if it began at the top: it stands at the bottom.
      const lower = await page.evaluate(() => document.querySelector('.message-scroller-content').getBoundingClientRect().top);
      found(lower);
      await page.mouse.move(pointer[0], pointer[1] + lower);
      await page.screenshot({ path: picture('today') });
      // Its first day is above everything that's selected in ours.
      await page.mouse.move(400, 890);
      copied.todays = await page.evaluate(() => {
        getSelection().selectAllChildren(document.querySelector('.message-scroller'));
        return getSelection().toString().split('\n').slice(1).join('\n');
      });
      await page.close();
    };
    await Promise.all([native(), chrome()]);
    // Today's copies no spaces between a name, a time and the text, though they're seen.
    const plain = (text) => text.replaceAll(' ', '').trimEnd();
    // An emoji's a picture there: only a real copy has it (compare/selecting.mjs).
    if (plain(copied.ours.replace(/🎉$/, '')) !== plain(copied.todays)) throw new Error(`${theme} ${display} copies\n${JSON.stringify(copied.ours)}, not\n${JSON.stringify(copied.todays)}`);
    copies.set(display, copied.ours);
    console.log(`${picture('both')}: ${sideBySide(picture('native'), picture('today'), picture('both')).toFixed(1)}% differs`);
  };
  // Two at a time.
  for (const theme of themes) await Promise.all([[theme, 'cozy', lists[0]], [theme, 'compact', lists[1]]].map(one));
  const starts = { cozy: 'Ann Smith 24/12/2025, 8:00\nThe first', compact: '8:00 Ann Smith The first' };
  for (const [display, start] of Object.entries(starts)) if (!copies.get(display).startsWith(start)) throw new Error(`${display} copies ${copies.get(display)}`);
  console.log('copied as today, with spaces');
} finally {
  await browser.close();
  rmSync(folder, { recursive: true });
}
// Today's component left timers behind.
process.exit(0);
