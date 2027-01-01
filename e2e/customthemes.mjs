// Settings → Appearance → Theme: custom themes (client/src/utils/customThemes.js), on a computer
// and a phone.
//   node e2e/serve.mjs &   then   node e2e/customthemes.mjs [dir]
import { mkdirSync, readFileSync } from 'node:fs';
import { launchChrome, signUp, devices, BASE } from './helpers.mjs';

const dir = process.argv[2];
if (dir) mkdirSync(dir, { recursive: true });
const shot = (page, name) => (dir ? page.screenshot({ path: `${dir}/${name}.png` }) : null);
const check = (ok, what) => {
  if (!ok) throw new Error(what);
  console.log(`  ok: ${what}`);
};
const OCEAN = {
  voicawTheme: 1, name: 'Ocean', base: 'dark',
  colors: {
    accent: '#1f6fb5', 'accent-hover': '#1a5f9c', 'accent-strong': '#154e80', 'accent-text': '#8cc8ff', 'accent-soft': '#1f6fb540',
    'bg-rail': '#07131c', 'bg-base': '#0b1c29', 'bg-subtle': '#102636', 'bg-elevated': '#183448', 'bg-hover': '#1a394f', link: '#8cc8ff',
  },
};
const give = (page, theme) => page.setInputFiles('input[aria-label="Theme file"]', {
  name: 'theme.json', mimeType: 'application/json', buffer: Buffer.from(typeof theme === 'string' ? theme : JSON.stringify(theme)),
});
const shown = (page) => page.evaluate(() => {
  const style = getComputedStyle(document.documentElement);
  return { base: document.documentElement.dataset.theme, accent: style.getPropertyValue('--vc-accent').trim(), bg: style.getPropertyValue('--vc-bg-base').trim() };
});

const browser = await launchChrome();
try {
  const { page } = await signUp(browser, 'alice');
  page.setDefaultTimeout(10_000);
  const open = () => page.goto(`${BASE}/settings/appearance#theme`).then(() => page.waitForSelector('.theme-actions'));
  await open();
  await page.click('.theme-option[data-value="dark"]');

  const [download] = await Promise.all([page.waitForEvent('download'), page.click('text=Export this theme')]);
  const dark = JSON.parse(readFileSync(await download.path(), 'utf8'));
  check(download.suggestedFilename() === 'dark.voicaw-theme.json' && Object.keys(dark.colors).length === 50, 'Dark exported with all 50 colours');
  check(dark.colors.accent === '#6a52c9' && dark.colors['accent-soft'] === '#6a52c92e', 'its colours are hex');

  await give(page, OCEAN);
  await page.waitForSelector('text=“Ocean” is ready');
  check((await shown(page)).accent === '#6a52c9', 'importing doesn’t switch to it');
  const tile = page.locator('.theme-option:has-text("Ocean")');
  check(await tile.locator('.theme-preview-rail').evaluate((el) => getComputedStyle(el).backgroundColor) === 'rgb(7, 19, 28)', 'its picture is in its colours');
  await tile.click();
  check((await shown(page)).accent === '#1f6fb5', 'chosen: its colours are on the page');
  await shot(page, 'ocean-settings');

  // Before the app starts: index.html's script alone, with the app's own script held back.
  await page.route('**/src/main.jsx*', (route) => route.abort());
  await page.reload();
  const early = await page.evaluate(() => [document.documentElement.dataset.theme, document.documentElement.style.getPropertyValue('--vc-bg-base')]);
  check(early[0] === 'dark' && early[1] === '#0b1c29', 'there before the app starts');
  await page.unroute('**/src/main.jsx*');
  await page.reload();
  await page.waitForSelector('.theme-actions');
  check((await shown(page)).bg === '#0b1c29', 'kept after a reload');

  await give(page, { ...OCEAN, base: 'light', colors: { accent: '#0a7d6c', fg: '#eeeeee', acent: '#000000' } });
  await page.waitForFunction(() => document.documentElement.dataset.theme === 'light');
  const replaced = await shown(page);
  check(replaced.accent === '#0a7d6c' && replaced.bg === '#eceaf1', 'the same name replaces it at once, the rest from Light');
  check(await page.isVisible('text=Some text may be hard to read') && await page.isVisible('text=ignored: acent'), 'hard to read and unknown colours are pointed out');
  const warning = await page.locator('.theme-import-result').evaluate((el) => [getComputedStyle(el).color, getComputedStyle(el).backgroundColor]);
  check(warning[0] === 'rgb(37, 34, 45)' && warning[1] === 'rgb(244, 243, 247)', 'the warning itself is in Light’s colours, so it can be read');
  await page.waitForTimeout(400); // colour transitions
  await shot(page, 'warnings');

  await give(page, '{ nope');
  await page.waitForSelector('.inline-error:has-text("valid JSON")');
  await give(page, { ...OCEAN, name: 'Bad', colors: { 'bg-base': 'url(https://example.com/x.png)' } });
  await page.waitForSelector('.inline-error:has-text("must be a hex colour")');
  check(!(await page.isVisible('.theme-option:has-text("Bad")')), 'bad files are refused');
  await shot(page, 'refused');

  await page.click('text=Delete this theme');
  await page.waitForFunction(() => document.documentElement.dataset.theme === 'dark');
  check((await shown(page)).accent === '#6a52c9' && !(await tile.count()), 'deleted: back to Dark');

  const phone = (await signUp(browser, 'bob', devices['Pixel 7'])).page;
  phone.setDefaultTimeout(10_000);
  await phone.goto(`${BASE}/settings/appearance`);
  await phone.waitForSelector('.theme-actions');
  await give(phone, { ...OCEAN, name: 'A rather long name for a theme 1' });
  await phone.waitForSelector('text=is ready');
  await phone.click('.theme-option:has-text("A rather long")');
  check(await phone.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), 'phone: nothing wider than the screen');
  await phone.locator('.theme-actions').scrollIntoViewIfNeeded();
  await shot(phone, 'phone');
  console.log('custom themes: all ok');
} finally {
  await browser.close();
}
