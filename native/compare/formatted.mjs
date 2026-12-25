// The message of app/examples/formatted.txt in the native window, and in Chrome as today's app shows it (its own
// component, MessageContent); then used: node native/compare/formatted.mjs <folder for the pictures> [themes, all six by default]
// (after: cargo build --features drive --example formatted)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, startNative, until } from './drive.mjs';
import { page as html, today } from './message.mjs';

const size = { width: 620, height: 900 };
const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const root = fileURLToPath(new URL('../..', import.meta.url));
const read = (path) => readFileSync(join(root, path), 'utf8');
const text = read('native/app/examples/formatted.txt').trimEnd();
const ok = (what) => console.log(`  ok   ${what}`);
async function use() {
  const app = await startNative({ program: 'examples/formatted', args: ['dark', 'a [link](https://x.y/z) ||secret [in](https://in.x) it||\n<#5> <@7>'], size: { width: 620, height: 200 }, display: ':95' });
  try {
    const pressed = () => app.log().split('\n').filter((line) => line.startsWith('pressed'));
    const [x, y] = await app.place('text');
    const at = (dx, dy = 12) => [x + dx, y + dy];
    await app.click(at(25));
    await until('the link', () => pressed().length === 1 && pressed()[0].includes('https://x.y/z'));
    ok('a link is pressed');
    await app.click(at(88));
    await app.click(at(88));
    await app.picture(join(out, 'used.png'));
    await until('the link in it', () => pressed().length === 2 && pressed()[1].includes('https://in.x'));
    ok('a spoiler shows itself first, then what is in it can be pressed');
    await app.click(at(25, 36));
    await until('the channel', () => pressed().length === 3 && pressed()[2].includes('Channel("5")'));
    ok('a channel is pressed');
    await app.click(at(400));
    await app.click(at(90, 36));
    if (pressed().length !== 3) throw new Error(`It pressed nothing: ${pressed()}`);
    ok('and nothing where nothing is');
  } finally {
    await app.close();
  }
}

// Tab comes to each in turn, and Enter presses it.
async function keys() {
  const text = 'a [link **bold**](https://x.y/z) ||hidden\nstill|| <#5> <#9>\nhttps://app.voicaw.com/guild/1/5 https://app.voicaw.com/guild/1/6 https://app.voicaw.com/settings/privacy';
  const app = await startNative({ program: 'examples/formatted', args: ['dark', text], size: { width: 620, height: 200 }, display: ':91' });
  try {
    const pressed = () => app.log().split('\n').filter((line) => line.startsWith('pressed'));
    const [x, y] = await app.place('text');
    const press = async (key, wanted) => {
      const before = pressed().length;
      await app.key(key);
      await until(wanted, () => pressed().length === before + 1 && pressed().at(-1).includes(wanted));
    };
    // The keyboard starts at what was pressed last.
    await app.click([x + 5, y + 12]);
    await app.key('Tab');
    await app.picture(join(out, 'keys-link.png'));
    await press('Return', 'https://x.y/z');
    await app.key('Tab');
    await app.picture(join(out, 'keys-spoiler.png'));
    await app.key('space');
    await app.picture(join(out, 'keys-shown.png'));
    await app.click([x + 5, y + 12]);
    for (const wanted of ['Channel("5")', 'Channel("5")', 'Page("/guild/1/6")', 'Page("/settings/privacy")']) {
      if (wanted === 'Channel("5")' && pressed().length === 1) await app.key('Tab');
      await app.key('Tab');
      await press('Return', wanted);
    }
    await press('ctrl+Return', 'address: "https://app.voicaw.com/settings/privacy"');
    ok('Tab comes to links, spoilers and channels, and Enter presses them');
    const count = pressed().length;
    await app.click([x + 20, y + 60]);
    await until('the mention', () => pressed().length === count + 1 && pressed().at(-1).includes('Channel("5")'));
    await app.click([x + 20, y + 12], 2);
    await until('the link outside', () => pressed().length === count + 2 && pressed().at(-1).includes('https://x.y/z'));
    ok('a link to a channel is its mention, and the middle button opens a link');
  } finally {
    await app.close();
  }
}

// A time that goes on counting does so by itself.
async function counts() {
  const soon = Math.floor(Date.now() / 1000) + 49;
  const app = await startNative({ program: 'examples/formatted', args: ['dark', `It starts <t:${soon}:R>`], size: { width: 620, height: 60 }, display: ':94' });
  try {
    const look = async (name) => { await app.picture(join(out, name)); return readFileSync(join(out, name)); };
    const first = await look('counts-1.png');
    if (Date.now() / 1000 > soon - 45) throw new Error('It took too long to start');
    await new Promise((done) => { setTimeout(done, (soon - 44.5) * 1000 - Date.now()); });
    const second = await look('counts-2.png');
    if (first.equals(second)) throw new Error('It went on saying the same');
    ok('a time goes on counting');
  } finally {
    await app.close();
  }
}

const clipboard = (display) => execFileSync('python3', ['-c', "import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.clipboard_get(type='UTF8_STRING'), end='')"], { env: { ...process.env, DISPLAY: display } }).toString();

async function code() {
  const line = `let a = [${'1, '.repeat(60)}];`;
  const app = await startNative({ program: 'examples/formatted', args: ['dark', '```js\n' + line + '\nend\n```'], size: { width: 620, height: 200 }, display: ':93' });
  try {
    const look = async (name) => { await app.picture(join(out, name)); return readFileSync(join(out, name)); };
    const [x, y] = await app.place('text');
    // Its colours come a moment after it.
    await new Promise((done) => { setTimeout(done, 1000); });
    const first = await look('code-1.png');
    await app.wheel([x + 100, y + 20], 3, 'shift');
    await new Promise((done) => { setTimeout(done, 400); });
    if (first.equals(await look('code-2.png'))) throw new Error('It did not scroll sideways');
    ok('shift and the wheel scroll code sideways');
    await app.click('copy-code');
    await until('the code', () => clipboard(app.display) === `${line}\nend`);
    await look('code-3.png');
    ok('its button copies it');
  } finally {
    await app.close();
  }
}

async function pictures() {
  const large = '🎉❤️ <:cat_1:12>\n👨‍👩‍👧‍👦 🇯🇵';
  const code = read('native/app/examples/formatted-code.txt').trimEnd();
  const [shown, shownLarge, shownCode] = await today([text, large, code]);
  const folder = mkdtempSync(join(tmpdir(), 'voicaw-formatted-'));
  const browser = await launchChrome(BARS);
  try {
    const one = async ([theme, shown, what, ...more], index) => {
      const called = what ? `${theme}-${what}` : theme;
      const picture = (name) => join(out, `formatted-${called}-${name}.png`);
      writeFileSync(join(folder, `${called}.html`), html(theme, shown));
      const native = async () => {
        const app = await startNative({ program: 'examples/formatted', args: [theme, ...more], size, display: `:${96 + index}` });
        try { await app.picture(picture('native')); } finally { await app.close(); }
      };
      const chrome = async () => {
        const page = await browser.newPage({ viewport: size });
        await page.goto(`file://${folder}/${called}.html`);
        await page.evaluate(() => document.fonts.ready);
        await page.screenshot({ path: picture('today') });
        await page.close();
      };
      await Promise.all([native(), chrome()]);
      console.log(`${picture('both')}: ${sideBySide(picture('native'), picture('today'), picture('both')).toFixed(1)}% differs`);
    };
    // Two at a time.
    const all = [...themes.map((theme) => [theme, shown]), [themes[0], shownLarge, 'large', large],
      ...['dark', 'light'].map((theme) => [theme, shownCode, 'code', code])];
    for (let at = 0; at < all.length; at += 2) await Promise.all(all.slice(at, at + 2).map(one));
  } finally {
    await browser.close();
    rmSync(folder, { recursive: true });
  }
}
const ended = await Promise.allSettled([pictures(), use(), keys(), counts(), code()]);
for (const { reason } of ended) if (reason) throw reason;
console.log('all good');
// Today's component left timers behind.
process.exit(0);
