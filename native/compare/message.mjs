// A message as today's app shows it: its own component (MessageContent), as HTML, and a page with its styles to put it in.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { JSDOM } from 'jsdom';
import { createServer } from 'vite';

const root = fileURLToPath(new URL('../..', import.meta.url));
const read = (path) => readFileSync(join(root, path), 'utf8');
const css = (name) => read(`client/src/assets/css/${name}.css`);
const icons = JSON.parse(read('native/assets/icons.json'));
const bell = `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${icons.bell[0]} ${icons.bell[1]}"><path d="${icons.bell[2]}"/></svg>`)}`;

// Today's component as HTML.
export async function today(texts) {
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

export function page(theme, shown) {
  const fonts = css('twemoji-font').replaceAll('../fonts/', `file://${root}/client/src/assets/fonts/`)
    + read('node_modules/@fontsource-variable/figtree/index.css').replaceAll('./files/', `file://${root}/node_modules/@fontsource-variable/figtree/files/`);
  const bootstrap = `@layer bootstrap{${read('node_modules/bootstrap/dist/css/bootstrap.min.css').replace(/@charset[^;]*;/, '')}}`;
  const light = ['light', 'slack'];
  return `<!doctype html><html lang="en" data-theme="${theme}" data-bs-theme="${light.includes(theme) ? 'light' : 'dark'}"><style>${bootstrap}</style>
    <style>${read('node_modules/@fortawesome/fontawesome-svg-core/styles.css')}${fonts}${read('node_modules/highlight.js/styles/atom-one-dark.css')}${css('voicaw')}${css('dms')}${css('guilds')}${css('hljs-light')}</style><style>body { margin: 0; overflow: hidden; } #at { box-sizing: border-box; height: 900px; padding: 16px; background: var(--vc-bg-subtle); }
    .dm-message-content { margin: 0; }</style><body><div id="at">${shown}</div>`;
}
