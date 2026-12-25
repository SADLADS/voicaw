// The message of app/examples/formatted.txt in the native window, and in Chrome as today's app shows it (its own
// component, MessageContent); then used: node native/compare/formatted.mjs <folder for the pictures> [themes, all six by default]
// (after: cargo build --features drive --example formatted)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { JSDOM } from 'jsdom';
import { createServer } from 'vite';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, startNative, until } from './drive.mjs';

const size = { width: 620, height: 900 };
const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const root = fileURLToPath(new URL('../..', import.meta.url));
const read = (path) => readFileSync(join(root, path), 'utf8');
const css = (name) => read(`client/src/assets/css/${name}.css`);
const text = read('native/app/examples/formatted.txt').trimEnd();
const icons = JSON.parse(read('native/assets/icons.json'));
const bell = `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${icons.bell[0]} ${icons.bell[1]}"><path d="${icons.bell[2]}"/></svg>`)}`;

// Today's component as HTML.
async function today(texts) {
  const vite = await createServer({
    root: join(root, 'client'), configFile: false, appType: 'custom', logLevel: 'error', esbuild: { jsx: 'automatic' },
    optimizeDeps: { noDiscovery: true }, server: { middlewareMode: true, hmr: false, ws: false, watch: null },
  });
  try {
    // Its settings are only read in a page.
    const { window } = new JSDOM('<div id="root"></div>', { url: 'http://localhost', pretendToBeVisual: true });
    for (const name of ['window', 'document', 'localStorage', 'navigator', 'location', 'HTMLElement', 'Element', 'Node', 'MutationObserver']) {
      Object.defineProperty(globalThis, name, { value: name === 'window' ? window : window[name], configurable: true, writable: true });
    }
    Object.defineProperty(window.navigator, 'language', { value: 'en-GB' });
    window.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {} });
    const load = (path) => vite.ssrLoadModule(path);
    const [React, { createRoot }, { flushSync }, { MemoryRouter }] = await Promise.all([import('react'), import('react-dom/client'), import('react-dom'), import('react-router-dom')]);
    const { MessageContent } = await load('/src/components/MessageList.jsx');
    const { buildEmojiIndex } = await load('/src/emoji/emojiIndex.js');
    const { EmojiContext } = await load('/src/emoji/emojiContext.js');
    const { ChannelMentionContext } = await load('/src/contexts.js');
    const data = JSON.parse(read('node_modules/@emoji-mart/data/sets/15/twitter.json'));
    const h = React.createElement;
    return texts.map((text) => {
      const message = h(MessageContent, {
        msg: { id: 1, plaintext: text, mention_everyone: true, reactions: [] }, user: { id: 1 }, s3Endpoint: 'https://s3',
        reactionNames: { 1: 'Me', 7: 'Ann Smith' }, mentionRoles: { 3: { name: 'Admins', color: '#e67e22' }, 4: { name: 'Mine' } }, myRoleIds: [4],
      });
      const channels = { channels: { 5: { id: 5, guildId: 1, name: 'general', type: 'text' } } };
      const place = window.document.body.appendChild(window.document.createElement('div'));
      flushSync(() => createRoot(place).render(h(MemoryRouter, null, h(EmojiContext.Provider, { value: buildEmojiIndex(data) },
        h(ChannelMentionContext.Provider, { value: channels }, message)))));
      return place.innerHTML
        .replaceAll(/src="\/emoji\/([^"]+)"/g, `src="file://${root}/node_modules/@twemoji/svg/$1"`)
        .replaceAll('https://s3/emojis/12', bell);
    });
  } finally {
    await vite.close();
  }
}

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
  const fonts = css('twemoji-font').replaceAll('../fonts/', `file://${root}/client/src/assets/fonts/`)
    + read('node_modules/@fontsource-variable/figtree/index.css').replaceAll('./files/', `file://${root}/node_modules/@fontsource-variable/figtree/files/`);
  const bootstrap = `@layer bootstrap{${read('node_modules/bootstrap/dist/css/bootstrap.min.css').replace(/@charset[^;]*;/, '')}}`;
  const light = ['light', 'slack'];
  const html = (theme, shown) => `<!doctype html><html lang="en" data-theme="${theme}" data-bs-theme="${light.includes(theme) ? 'light' : 'dark'}"><style>${bootstrap}</style>
    <style>${read('node_modules/@fortawesome/fontawesome-svg-core/styles.css')}${fonts}${read('node_modules/highlight.js/styles/atom-one-dark.css')}${css('voicaw')}${css('dms')}${css('guilds')}${css('hljs-light')}</style><style>body { margin: 0; overflow: hidden; } #at { box-sizing: border-box; height: 900px; padding: 16px; background: var(--vc-bg-subtle); }
    .dm-message-content { margin: 0; }</style><body><div id="at">${shown}</div>`;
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
const ended = await Promise.allSettled([pictures(), use(), counts(), code()]);
for (const { reason } of ended) if (reason) throw reason;
console.log('all good');
// Today's component left timers behind.
process.exit(0);
