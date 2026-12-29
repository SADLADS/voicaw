// The messages of app/examples/messages.json in the native window, and in Chrome as today's app shows them (its own
// component, MessageList), with pictures and compact: node native/compare/messages.mjs <folder for the pictures> [themes, all six by default]
// (after: cargo build --features drive --example messages)
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import sharp from 'sharp';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, startNative, until } from './drive.mjs';
import { page as html, todaysList } from './message.mjs';

// Those with pictures are higher.
const sizes = (scene) => ({ width: 620, height: ['attachments', 'videos'].includes(scene) ? 1900 : ['previews', 'held', 'gifs', 'gates'].includes(scene) ? 1380 : 900 });
const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const root = fileURLToPath(new URL('../..', import.meta.url));
const pointer = [400, 122];
// Some are of a while before now: the same now for both.
process.env.NOW = `${Math.floor(Date.now() / 1000)}`;
const read = (name) => JSON.parse(readFileSync(join(root, `native/app/examples/${name}.json`), 'utf8')).map((of) => (of.ago ? { ...of, at: process.env.NOW - of.ago } : of));
// Which messages, and where the new ones start: in the middle of a day, and where one does.
const scenes = [['messages', null], ['replies', 7], ['messages', 6], ['notices', null], ['forwards', null], ['polls', null], ['votes', null], ['unsent', null], ['previews', null], ['held', null], ['attachments', null], ['voices', null], ['videos', null], ['gifs', null], ['gates', null]];
if (process.env.SCENES) scenes.splice(0, scenes.length, ...scenes.filter(([name]) => process.env.SCENES.split(',').includes(name)));
const lists = [];
for (const [name, from] of scenes) lists.push(await todaysList(read({ held: 'previews', gates: 'gifs' }[name] ?? name), from, { youtubeEmbeds: false, linkPreviews: !['held', 'gates'].includes(name), gifs: name !== 'gates' }));
const copies = new Map();
const clipboard = (display) => execFileSync('python3', ['-c', "import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.clipboard_get(type='UTF8_STRING'), end='')"], { stdio: ['ignore', 'pipe', 'ignore'], env: { ...process.env, DISPLAY: display } }).toString();
const folder = mkdtempSync(join(tmpdir(), 'voicaw-messages-'));
// The pictures that messages have, for both: nothing is fetched.
process.env.PICTURES = join(folder, 'pictures');
mkdirSync(process.env.PICTURES);
for (const [name, width, height] of [['wide.png', 800, 500], ['small.png', 100, 60], ['tall.jpg', 300, 900], ['wide.bin', 800, 500], ['small.bin', 100, 60], ['tall.bin', 300, 900]]) {
  const drawing = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><linearGradient id="g" x2="1" y2="1"><stop stop-color="#e67e22"/><stop offset="1" stop-color="#2980b9"/></linearGradient><rect width="100%" height="100%" fill="url(#g)"/><circle cx="50%" cy="50%" r="20%" fill="#fff"/></svg>`;
  await sharp(Buffer.from(drawing)).toFormat(name === 'tall.jpg' ? 'jpeg' : 'png').toFile(join(process.env.PICTURES, name));
}
const browser = await launchChrome(BARS);
try {
  const one = async ([theme, display, shown, [scene, from]], index) => {
    const size = sizes(scene);
    const isPlain = scene === 'messages' && from == null;
    const called = isPlain ? theme : `${theme}-${scene === 'messages' ? 'new' : scene}`;
    const picture = (name) => join(out, `messages-${called}-${display}-${name}.png`);
    const file = join(folder, `${called}-${display}.html`);
    writeFileSync(file, html(theme, shown.replaceAll('src="https://pictures.test/', `src="file://${process.env.PICTURES}/`).replaceAll('loading="lazy"', '')).replace('<html ', `<html data-message-display="${display}" `).replace('</style><body>', `#at { padding: 0 !important; height: ${size.height}px !important; }  .message-scroller { height: ${size.height}px; } </style><body>`).replace('.dm-message-content { margin: 0; }', ''));
    const copied = {};
    let found;
    const top = new Promise((done) => { found = done; });
    const native = async () => {
      const app = await startNative({ program: 'examples/messages', args: [theme, display, scene, ...(from == null ? [] : [`new=${from}`])], size, display: `:${98 + index}` });
      // Over the second one: its time shows.
      try {
        await app.move([pointer[0], pointer[1] + (await top)]);
        await app.picture(picture('native'));
        // On the first one's text.
        const lower = ['polls', 'votes'].includes(scene) ? [22, 41] : [0, 0];
        await app.click(display === 'cozy' ? [100, 98 + lower[0] + (await top)] : [180, 71 + lower[1] + (await top)]);
        await app.key('ctrl+a');
        await app.key('ctrl+c');
        copied.ours = await until('something copied', () => { try { return clipboard(app.display); } catch { return null; } });
        if (isPlain && theme === themes[0] && display === 'cozy') {
          const pressed = () => app.log().split('\n').filter((line) => line.startsWith('pressed')).join();
          // A picture, a name, "edited", then a time and a pin, which do nothing.
          for (const at of [[32, 86], [100, 74], [212, 203], [200, 75], [237, 204]]) await app.click([at[0], at[1] + (await top)]);
          await until('what was pressed', () => pressed() === 'pressed Author,pressed Author,pressed Versions');
        }
        // Two are chosen one after the other, then it's asked for; its results, and back.
        if (scene === 'polls' && theme === themes[0] && display === 'cozy') {
          const pressed = () => app.log().split('\n').filter((line) => line.startsWith('pressed')).join();
          const at = async (x, y) => app.click([x, y + (await top)]);
          await at(300, 180); await at(300, 226); await at(462, 340);
          await until('a vote', () => pressed() === 'pressed Vote(["aaaaaaa2"])');
          await app.move([600, size.height - 10]);
          await app.picture(picture('chosen'));
          await at(375, 340); await at(300, 180);
          await until('who chose it', () => pressed().endsWith('pressed Voters("aaaaaaa1")'));
          await app.picture(picture('results'));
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
      await page.mouse.move(400, size.height - 10);
      copied.todays = await page.evaluate(() => {
        getSelection().selectAllChildren(document.querySelector('.message-scroller'));
        return getSelection().toString().split('\n').slice(1).join('\n');
      });
      await page.close();
    };
    await Promise.all([native(), chrome()]);
    // Today's also copies a pin's time and how many reacted under a poll's result, on lines of their own; ours doesn't.
    // Today's copies no spaces between a name, a time and the text, though they're seen.
    const plain = (text) => text.replaceAll(/ |😄|📎|🍕|:blob:/gu, '').split('\n').filter((line) => scene !== 'notices' || !/^(\d+(:\d+)?)?$/.test(line)).join('\n').trimEnd();
    // An emoji's a picture there (and a file, so far, just its name here): only a real copy has it (compare/selecting.mjs).
    // Its buttons and how many voted too; ours only what a poll asks.
    if (['polls', 'votes'].includes(scene)) {
      const lines = plain(copied.ours).split('\n');
      copied.todays = copied.todays.split('\n').filter((line) => lines.includes(plain(line))).join('\n');
    }
    // The same of cards; what a video's box says isn't text in ours, and where empty lines are differs.
    // Of a file only its name's copied, in its line; today's has it, its size and its buttons on lines of their own.
    if (['attachments', 'voices', 'videos', 'gifs', 'gates'].includes(scene)) {
      copied.ours = copied.ours.replaceAll('\n', '');
      copied.todays = copied.todays.split('\n').filter((line) => !/^((\d+ pages? · )?[\d.]+ [KM]?B|Read|Open|Spoiler|Show|GIF from KLIPY|Picture from .*)$/i.test(line.trim())).join('');
    } else if (['previews', 'held'].includes(scene)) {
      copied.ours = copied.ours.split('\n').filter(Boolean).join('\n');
      const lines = plain(copied.ours).split('\n');
      copied.todays = copied.todays.split('\n').filter((line, at, all) => lines.includes(plain(line)) && all[at - 1] !== 'YouTube video').join('\n');
    }
    // Of a voice message ours has its name, and today's its time and speed.
    if (scene === 'voices') {
      copied.ours = copied.ours.replaceAll(/(one|two|three|four)\.webm/g, '');
      copied.todays = copied.todays.replaceAll(/(1:05|0:04|1:02:05|0:00)1×/g, '');
    }
    if (plain(copied.ours.replace(/🎉$/, '')) !== plain(copied.todays)) throw new Error(`${theme} ${display} copies\n${JSON.stringify(copied.ours)}, not\n${JSON.stringify(copied.todays)}`);
    if (isPlain) copies.set(display, copied.ours);
    console.log(`${picture('both')}: ${sideBySide(picture('native'), picture('today'), picture('both')).toFixed(1)}% differs`);
  };
  for (const theme of themes) {
    // All to their end, so that each closes what it started.
    const all = scenes.flatMap((scene, at) => ['cozy', 'compact'].map((display, which) => [theme, display, lists[at][which], scene]));
    // Six at a time: each has its own screen.
    for (let from = 0; from < all.length; from += 6) {
      const done = await Promise.allSettled(all.slice(from, from + 6).map(one));
      for (const { reason } of done) if (reason) throw reason;
    }
  }
  const starts = { cozy: 'Ann Smith 24/12/2025, 8:00\nThe first', compact: '8:00 Ann Smith The first' };
  for (const [display, start] of Object.entries(starts)) if (!process.env.SCENES && !copies.get(display).startsWith(start)) throw new Error(`${display} copies ${copies.get(display)}`);
  console.log('copied as today, with spaces');
} finally {
  await browser.close();
  rmSync(folder, { recursive: true });
}
// Today's component left timers behind.
process.exit(0);
