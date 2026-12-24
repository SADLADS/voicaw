// The page of app/examples/gallery.rs, and the same drawn by Chrome with the React app's fonts and
// colours: node native/compare/gallery.mjs <folder for the pictures> [themes, all six by default]
// (after: cargo build --example gallery)
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launchChrome } from '../../e2e/helpers.mjs';
import { sideBySide, startNative } from './drive.mjs';

const size = { width: 700, height: 560 };
const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const root = fileURLToPath(new URL('../..', import.meta.url));
const rust = readFileSync(join(root, 'native/app/examples/gallery.rs'), 'utf8');
const lines = [...rust.split('const LINES')[1].split('];')[0].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
const icons = JSON.parse(readFileSync(join(root, 'native/assets/icons.json'), 'utf8'));
const names = [...rust.split('const ICONS')[1].split('];')[0].matchAll(/icon::(\w+)/g)].map((m) => m[1].toLowerCase().replaceAll('_', '-'));
const css = readFileSync(join(root, 'client/src/assets/css/voicaw.css'), 'utf8');
const emoji = readFileSync(join(root, 'client/src/assets/css/twemoji-font.css'), 'utf8').replaceAll('../fonts/', `file://${root}/client/src/assets/fonts/`);
const figtree = readFileSync(join(root, 'node_modules/@fontsource-variable/figtree/index.css'), 'utf8').replaceAll('./files/', `file://${root}/node_modules/@fontsource-variable/figtree/files/`);

const html = (theme) => `<!doctype html><html data-theme="${theme}"><style>${figtree}${emoji}${css}
  body { margin: 0; padding: 24px; display: flex; flex-direction: column; gap: 10px; height: 512px;
    background: var(--vc-bg-base); color: var(--vc-fg); font-family: var(--bs-body-font-family); font-size: 15px; line-height: 1.618; }
  svg { width: 20px; height: 20px; fill: var(--vc-accent-text); } .icons { display: flex; gap: 14px; }</style>
  ${lines.map((l) => `<div>${l.replace('&', '&amp;')}</div>`).join('')}
  ${[400, 500, 600, 700, 800].map((w) => `<div style="font-weight:${w}">Weight: Voicaw, a chat for friends 🐦</div>`).join('')}
  <div style="font-style:italic">Slanted: Voicaw, a chat for friends</div>
  <div style="font-style:italic;font-weight:700">Slanted and bold</div>
  <div class="icons">${names.map((n) => `<svg viewBox="0 0 ${icons[n][0]} ${icons[n][1]}"><path d="${icons[n][2]}"/></svg>`).join('')}</div>`;
const folder = mkdtempSync(join(tmpdir(), 'voicaw-gallery-'));
const browser = await launchChrome();
try {
  for (const theme of themes) {
    const picture = (name) => join(out, `gallery-${theme}-${name}.png`);
    writeFileSync(join(folder, 'page.html'), html(theme));
    const page = await browser.newPage({ viewport: size });
    await page.goto(`file://${folder}/page.html`);
    const missing = await page.evaluate(async () => {
      const wanted = [['15px "Voicaw Twemoji"', '🐦'], ...[400, 500, 600, 700, 800].map((w) => [`${w} 15px "Figtree Variable"`, 'aŁ'])];
      const found = await Promise.all(wanted.map(([font, text]) => document.fonts.load(font, text)));
      await document.fonts.ready;
      return wanted.filter((_, at) => !found[at].length).map(([font]) => font);
    });
    if (missing.length) throw new Error(`Fonts that didn't load: ${missing.join(', ')}`);
    await page.screenshot({ path: picture('today') });
    await page.close();
    const app = await startNative({ program: 'examples/gallery', args: [theme], size });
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
