// What Chrome makes of each theme's colours, for client/src/theme.rs's test:
// node native/vectors/themes.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { launchChrome } from '../../e2e/helpers.mjs';

const css = readFileSync(new URL('../../client/src/assets/css/voicaw.css', import.meta.url), 'utf8');
const browser = await launchChrome();
try {
  const page = await browser.newPage();
  await page.setContent(`<style>${css}</style>`);
  const themes = await page.evaluate((names) => {
    const colours = (element) => {
      const style = getComputedStyle(element);
      const found = {};
      for (const name of [...document.styleSheets[0].cssRules].filter((r) => r.selectorText?.startsWith(':root,')).flatMap((r) => [...r.style])) {
        const value = style.getPropertyValue(name).trim();
        if (!name.startsWith('--vc-') || !/^(#|rgb)/.test(value)) continue;
        // Chrome's own reading of the colour, as red, green, blue and alpha.
        const probe = document.createElement('i');
        probe.style.color = value;
        document.body.append(probe);
        const [r, g, b, a = 1] = getComputedStyle(probe).color.match(/[\d.]+/g).map(Number);
        probe.remove();
        found[name.slice(5).replaceAll('-', '_')] = ((r << 24) | (g << 16) | (b << 8) | Math.round(a * 255)) >>> 0;
      }
      return found;
    };
    const box = (parent, set) => parent.appendChild(Object.assign(document.createElement('div'), set));
    const out = {};
    for (const name of names) {
      const preview = box(document.body, {});
      preview.dataset.themePreview = name;
      out[name] = colours(preview);
      if (name === 'slack') out['slack side'] = colours(box(preview, { className: 'theme-preview-side' }));
    }
    return out;
  }, ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack']);
  writeFileSync(new URL('data/themes.json', import.meta.url), `${JSON.stringify(themes)}\n`);
} finally {
  await browser.close();
}
