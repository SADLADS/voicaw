// The composer in the native app beside today's, in every theme: node native/compare/composer.mjs <folder for the pictures> [themes]
// (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, until } from './drive.mjs';
import { page as html, todaysComposer } from './message.mjs';
import { pair, wait } from './pair.mjs';

const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const trouble = JSON.parse(readFileSync(new URL('../../client/src/i18n/en-GB/chat.json', import.meta.url), 'utf8')).chat.pane.jumpFailed;
const states = [['empty', {}], ['full', { forward: 'What it said, and **more**', reply: true, trouble, typed: 'Something to say', typing: true }]];
const shown = await todaysComposer(states.map(([, state]) => state));
const folder = mkdtempSync(join(tmpdir(), 'voicaw-composer-'));
const { ann, does, open, close } = await pair(3397, ':115');
const browser = await launchChrome(BARS);
// The lower part of a window of 620 by 600, under its title bar.
const [WIDTH, HEIGHT] = [620, 180];
let app;
try {
  const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT }, reducedMotion: 'reduce' });
  for (const theme of themes) {
    app = await open(theme, theme, 'yes');
    for (const [index, [name]] of states.entries()) {
      const picture = (whose) => join(out, `composer-${theme}-${name}-${whose}.png`);
      if (name === 'full') {
        await does('write', ann, `for ${theme}`);
        await app.shows(theme, ([, , all]) => all.at(-1) === `for ${theme}`);
        await app.key('F3');
        await app.key('F5');
        await app.place('onward');
        await app.type('Something to say');
        // Something went wrong.
        await app.key('F4');
        await does('typing', ann);
        await until('who is typing', () => app.has('typing'));
      }
      await app.move([300, 200]);
      await wait(300);
      await app.picture(picture('whole'));
      const file = join(folder, 'page.html');
      writeFileSync(file, html(theme, shown[index]).replace('</style><body>', ` #at { padding: 0 !important; height: ${HEIGHT}px !important; } .vc-column { height: 100%; display: flex; flex-direction: column; } </style><body>`));
      await page.goto(`file://${file}`);
      await page.evaluate(() => { document.querySelector('#dm-input').focus(); return document.fonts.ready; });
      await page.screenshot({ path: picture('today') });
      execFileSync('convert', [picture('whole'), '-crop', `${WIDTH}x${HEIGHT}+0+${632 - HEIGHT}`, '+repage', picture('native')]);
      console.log(`${picture('both')}: ${sideBySide(picture('native'), picture('today'), picture('both')).toFixed(1)}% differs`);
    }
    await app.close();
  }
} finally {
  await app?.close();
  await browser.close();
  await close();
  rmSync(folder, { recursive: true, force: true });
}
