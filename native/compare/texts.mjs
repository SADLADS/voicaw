// The lines of app/examples/texts.txt in the native window, and in Chrome as today's message box
// shows them: node native/compare/texts.mjs <folder for the pictures> [themes, all six by default]
// (after: cargo build --example texts)
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launchChrome } from '../../e2e/helpers.mjs';
import { load } from '../vectors/app.mjs';
import { sideBySide, startNative } from './drive.mjs';

const size = { width: 620, height: 900 };
const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const root = fileURLToPath(new URL('../..', import.meta.url));
const read = (path) => readFileSync(join(root, path), 'utf8');
const message = read('native/app/examples/texts.txt').trimEnd();
const icons = JSON.parse(read('native/assets/icons.json'));
const bell = `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${icons.bell[0]} ${icons.bell[1]}"><path d="${icons.bell[2]}"/></svg>`)}`;

const { textToDoc, markdownPreview } = await load(['editor/messageDoc', 'editor/markdownPreview']);
const doc = textToDoc(message, {
  resolveCustomEmoji: () => bell,
  resolveMention: (id) => (id === '7' ? 'Ann Smith' : null),
  resolveRole: (id) => (id === '3' ? { name: 'Admins', color: '#e67e22' } : null),
  resolveChannel: (id) => (id === '5' ? { name: 'general' } : null),
});
const escape = (text) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;');
const attributes = (all) => Object.entries(all).map(([name, value]) => ` ${name}="${value}"`).join('');
const texts = [];
doc.forEach((p) => texts.push(p.textBetween(0, p.content.size, undefined, () => '\ufffc')));
const shown = markdownPreview(texts);
const lines = [];
doc.forEach((p, _, index) => {
  const { block, spans } = shown[index];
  const cuts = [...new Set([0, p.content.size, ...spans.flatMap((s) => [s.from, s.to])])].sort((a, b) => a - b);
  let html = '';
  p.forEach((node, offset) => {
    if (!node.isText) {
      const [tag, given, label] = node.type.name === 'timestamp' ? ['span', { class: 'timestamp editor-timestamp' }, 'in 3 hours'] : node.type.spec.toDOM(node);
      html += tag === 'img' ? `<img${attributes(given)}>` : `<${tag}${attributes(given)}>${escape(label)}</${tag}>`;
      return;
    }
    const own = [...new Set([offset, offset + node.nodeSize, ...cuts])].filter((at) => at >= offset && at <= offset + node.nodeSize).sort((a, b) => a - b);
    let open = [];
    own.slice(0, -1).forEach((from, i) => {
      // One element per span for as long as it lasts, as its padding is at its ends.
      const wanted = spans.filter((s) => s.to > s.from && s.from <= from && s.to > from);
      const same = open.findIndex((s, at) => s !== wanted[at]);
      const kept = same < 0 ? open.length : same;
      html += '</span>'.repeat(open.length - kept) + wanted.slice(kept).map((s) => `<span class="${s.className}">`).join('');
      open = wanted;
      html += escape(node.text.slice(from - offset, own[i + 1] - offset));
    });
    html += '</span>'.repeat(open.length);
  });
  lines.push(`<p${block ? ` class="${block}"` : ''}>${html || '<br>'}</p>`);
});

const fonts = read('client/src/assets/css/twemoji-font.css').replaceAll('../fonts/', `file://${root}/client/src/assets/fonts/`)
  + read('node_modules/@fontsource-variable/figtree/index.css').replaceAll('./files/', `file://${root}/node_modules/@fontsource-variable/figtree/files/`);
const html = (theme) => `<!doctype html><html lang="en" data-theme="${theme}"><style>${fonts}${read('client/src/assets/css/voicaw.css')}${read('client/src/assets/css/dms.css')}
  * { box-sizing: border-box; } body { margin: 0; background: var(--vc-bg-elevated); font-family: var(--bs-body-font-family); font-size: 15px; }
  .message-editor { max-height: none; white-space: pre-wrap; font-size: 16px; }</style><div class="message-editor">${lines.join('')}</div>`;
const folder = mkdtempSync(join(tmpdir(), 'voicaw-texts-'));
const browser = await launchChrome();
try {
  for (const theme of themes) {
    const picture = (name) => join(out, `texts-${theme}-${name}.png`);
    writeFileSync(join(folder, 'page.html'), html(theme));
    const page = await browser.newPage({ viewport: size });
    await page.goto(`file://${folder}/page.html`);
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: picture('today') });
    await page.close();
    const app = await startNative({ program: 'examples/texts', args: [theme], size });
    try {
      await app.picture(picture('native'));
    } finally {
      await app.close();
    }
    const differs = sideBySide(picture('native'), picture('today'), picture('both'));
    console.log(`${picture('both')}: ${differs.toFixed(1)}% differs`);
  }
} finally {
  await browser.close();
  rmSync(folder, { recursive: true });
}
