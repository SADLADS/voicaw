// Selecting over messages with the mouse, and copying: the same done in the native window (app/examples/formatted.rs) and in
// Chrome with today's messages: node native/compare/selecting.mjs <folder for the pictures>
// (after: cargo build --features drive --example formatted)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome } from '../../e2e/helpers.mjs';
import { sideBySide, startNative } from './drive.mjs';
import { page as html, today } from './message.mjs';

const [out = '.'] = process.argv.slice(2);
const size = { width: 620, height: 900 };
const messages = [
  'one **two** three\nfour <@7> five six 😄 <:cat_1:12> end',
  '# Title\npara\n\nafter blank\n- a\n- b\n  - c\n1. n\n> quote\n> more\n\nlast',
  '```js\nlet a = 1;\n\nb\n```\nafter `code` ||hidden|| [l](https://x.y/) <#5>',
  '🎉 <:cat_1:12>',
  'last one, and the words go on until they need another row, which is after about here, or a little later',
];
// [what, how]: drag from and to, or a place pressed so many times. `with`: a key pressed after it.
const cases = [
  ['in a line', { drag: [60, 28, 120, 28] }],
  ['to the next line', { drag: [60, 28, 120, 54] }],
  ['back to the line before', { drag: [120, 54, 60, 28] }],
  ['over a mention and emoji', { drag: [22, 54, 260, 54] }],
  ['to the next message', { drag: [60, 28, 40, 84] }],
  ['back over several', { drag: [300, 545, 60, 28] }],
  ['over lists and a quote', { drag: [40, 110, 60, 300] }],
  ['in code', { drag: [30, 390, 90, 390] }],
  ['past a hidden spoiler', { drag: [20, 465, 400, 465] }],
  ['to under everything', { drag: [60, 28, 60, 880] }],
  ['past the end of a line', { drag: [60, 28, 590, 28] }],
  ['a word', { press: [60, 28], times: 2 }],
  ['a name', { press: [80, 54], times: 2 }],
  ['a word in code', { press: [32, 390], times: 2 }],
  ['a line', { press: [60, 54], times: 3 }],
  ['from there to where Shift is held', { press: [60, 28], times: 1, then: [90, 113] }],
  ['to over everything', { drag: [90, 113, 120, 4] }],
  ['everything', { press: [60, 28], times: 1, key: 'ctrl+a' }],
];
const picture = (who) => join(out, `selecting-${who}.png`);
const wait = (ms) => new Promise((done) => { setTimeout(done, ms); });

async function chrome() {
  const folder = mkdtempSync(join(tmpdir(), 'voicaw-selecting-'));
  const browser = await launchChrome();
  try {
    const shown = (await today(messages)).map((one) => `<div class="each-dm-message-wrapper" style="display: block; padding: 0; margin: 0">${one}</div>`);
    writeFileSync(join(folder, 'page.html'), html('dark', shown.join('')));
    const context = await browser.newContext({ viewport: size });
    const page = await context.newPage();
    await page.goto(`file://${folder}/page.html`);
    await page.evaluate(() => document.fonts.ready);
    const paper = await context.newPage();
    await paper.setContent('<textarea></textarea>');
    const copied = [];
    for (const [what, { drag, press, times, then, key }] of cases) {
      await page.bringToFront();
      await page.evaluate(() => getSelection().removeAllRanges());
      if (drag) {
        await page.mouse.move(drag[0], drag[1]);
        await page.mouse.down();
        await page.mouse.move(drag[2], drag[3], { steps: 6 });
        await page.mouse.up();
      } else {
        await page.mouse.click(...press, { clickCount: times });
        if (then) {
          await page.keyboard.down('Shift');
          await page.mouse.click(...then);
          await page.keyboard.up('Shift');
        }
      }
      if (key) await page.keyboard.press('Control+A');
      if (what === 'back over several') await page.screenshot({ path: picture('today') });
      await page.keyboard.press('Control+C');
      await paper.bringToFront();
      await paper.fill('textarea', '');
      await paper.focus('textarea');
      await paper.keyboard.press('Control+V');
      // Three clicks there take the line's end along, which ours leaves.
      const text = await paper.inputValue('textarea');
      copied.push(times === 3 ? text.trimEnd() : text);
    }
    return copied;
  } finally {
    await browser.close();
    rmSync(folder, { recursive: true });
  }
}

async function native() {
  const app = await startNative({ program: 'examples/formatted', args: ['dark', messages.join('\n===\n')], size, display: ':92' });
  const env = { ...process.env, DISPLAY: app.display };
  const clipboard = (which) => {
    try {
      return execFileSync('python3', ['-c', `import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.selection_get(selection='${which}', type='UTF8_STRING'), end='')`], { env, stdio: ['ignore', 'pipe', 'ignore'] }).toString();
    } catch {
      return '';
    }
  };
  try {
    await app.place('text');
    await wait(1000);
    const copied = [];
    for (const [what, { drag, press, times, then, key }] of cases) {
      // Not the same press twice.
      await wait(600);
      if (drag) await app.drag(drag.slice(0, 2), drag.slice(2));
      else await [app.click, app.doubleClick, app.tripleClick][times - 1](press);
      if (then) await app.click(then, 1, 'shift');
      if (key) await app.key(key);
      if (what === 'back over several') await app.picture(picture('native'));
      await app.key('ctrl+c');
      await wait(150);
      copied.push(clipboard('CLIPBOARD'));
      if (clipboard('PRIMARY') !== copied.at(-1)) throw new Error(`${what}: the middle button would paste ${JSON.stringify(clipboard('PRIMARY'))}`);
    }
    if (app.log().includes('pressed')) throw new Error('Selecting pressed something');
    return copied;
  } finally {
    await app.close();
  }
}

const [ours, theirs] = await Promise.all([native(), chrome()]);
let same = 0;
for (const [index, [what]] of cases.entries()) {
  if (ours[index] === theirs[index]) same += 1;
  else console.log(`  ${what}:\n    ours   ${JSON.stringify(ours[index])}\n    today  ${JSON.stringify(theirs[index])}`);
}
console.log(`${picture('both')}: ${sideBySide(picture('native'), picture('today'), picture('both')).toFixed(1)}% differs`);
console.log(`${same} of ${cases.length} the same`);
process.exit(same === cases.length ? 0 : 1);
