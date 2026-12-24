// What's underlined as misspelled, in today's message box and the native one, after the same typing;
// and a picture of both: node native/compare/spelling.mjs <folder for the picture> (after: cargo build
// --features drive --example box)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startNative, until } from './drive.mjs';
import { startToday } from './today.mjs';

const out = process.argv[2] ?? '.';
// What's in the box, then keys, { type } or 'look': the words underlined by then.
const cases = [
  ['', [{ type: 'a wrold' }, 'look', { type: ' ' }, 'look', 'BackSpace', 'look', { type: 's' }, 'look', 'ctrl+Home', 'look']],
  ['', [{ type: 'teh cat' }, 'ctrl+Home', 'look', { type: 'so ' }, 'look', 'Delete', 'look', { type: 't' }, 'look', 'ctrl+End', 'look']],
  ['teh `wrold` **wrold** ||wrold|| <:cat:12>wrold', ['look', 'ctrl+Home', 'look']],
  ['```\nteh\n```\nteh\n> teh ```teh```', ['ctrl+Home', 'look']],
  ['```\nteh', ['ctrl+Home', 'look', 'Delete', 'look', { type: '`' }, 'look']],
  ['colour color organise organize alot dont don\'t o’clock london London', ['ctrl+Home', 'look']],
  ['Привет สวัสดีครับ 日本語 café naive NASA iPhone abc1 a_b @teh #teh :teh: https://teh.wrold teh@wrold.com', ['ctrl+Home', 'look']],
  ['teh wrold', ['ctrl+Home', 'look', 'ctrl+Right', 'Return', 'look', 'BackSpace', 'look']],
  ['one wrold two', ['ctrl+Home', 'look', 'ctrl+shift+Right', 'ctrl+shift+Right', 'look', 'BackSpace', 'look', 'ctrl+z', 'look']],
  ['wrold', ['shift+Home', 'look', 'End', 'look']],
];
// Enter sends; a new line is with Shift.
for (const [, steps] of cases) steps.forEach((step, at) => { if (step === 'Return') steps[at] = 'shift+Return'; });
const PICTURE = 'Thsi is a misspeled mesage, qwertyuiop and gjpqy\nwith teh secnd line';
const BROWSER = { ctrl: 'Control', shift: 'Shift', Left: 'ArrowLeft', Right: 'ArrowRight', BackSpace: 'Backspace', Return: 'Enter' };
// Longer than it takes to be checked.
const settle = () => new Promise((resolve) => { setTimeout(resolve, 400); });

async function today() {
  const app = await startToday();
  try {
    const { signUp, BASE } = await import('../../e2e/helpers.mjs');
    const { page } = await signUp(app.browser, 'ann');
    await page.evaluate(() => Object.entries({ spellcheckLanguage: 'en-GB', seasonalThemesOff: '1', theme: 'dark' }).forEach(([name, value]) => localStorage.setItem(name, value)));
    await page.goto(`${BASE}/dm/notes`);
    const box = page.locator('#dm-input');
    await box.waitFor();
    await page.waitForLoadState('networkidle');
    const put = (text) => page.evaluate(async (message) => {
      const { editorFor } = await import('/src/editor/editorRegistry.js');
      const editor = editorFor(document.querySelector('#dm-input'));
      editor.setText(message);
      editor.focus();
    }, text);
    // Until its dictionary is there.
    await put('teh ');
    await page.locator('#dm-input .spelling-error').waitFor();
    const answers = [];
    for (const [text, steps] of cases) {
      await put(text);
      await page.keyboard.press('Control+End');
      for (const step of steps) {
        if (step === 'look') {
          await settle();
          answers.push(await page.evaluate(() => [...document.querySelectorAll('#dm-input .spelling-error')].map((one) => one.textContent)));
        } else if (step.type) await page.keyboard.type(step.type);
        else await page.keyboard.press(step.split('+').map((key) => BROWSER[key] ?? key).join('+'));
      }
    }
    await put(PICTURE);
    await page.keyboard.press('Control+Home');
    await settle();
    const { x, y } = await box.boundingBox();
    await page.screenshot({ path: join(out, 'spelling-today.png'), clip: { x, y, width: 420, height: 64 } });
    return answers;
  } finally {
    await app.close();
  }
}

async function native() {
  const folder = mkdtempSync(join(tmpdir(), 'voicaw-spelling-'));
  writeFileSync(join(folder, 'texts.json'), JSON.stringify([...cases.map(([text]) => text), PICTURE]));
  const app = await startNative({ program: 'examples/box', args: [join(folder, 'texts.json')], size: { width: 629, height: 260 } });
  try {
    const answers = [];
    for (const [, steps] of cases) {
      await app.key('F5');
      await app.key('ctrl+End');
      for (const step of steps) {
        if (step === 'look') {
          await settle();
          await app.key('F7');
          const said = () => app.log().split('\n').filter((line) => line.startsWith('wrong '));
          await until('what is underlined', () => said().length > answers.length);
          answers.push(JSON.parse(said().at(-1).slice(6)));
        } else if (step.type) await app.type(step.type);
        else await app.key(step);
      }
    }
    await app.key('F5');
    await app.key('ctrl+Home');
    await settle();
    const picture = join(out, 'spelling-native.png');
    await app.picture(picture);
    const [x, y] = await app.place('box');
    execFileSync('magick', [picture, '-crop', `420x64+${x}+${y}`, '+repage', picture]);
    return answers;
  } finally {
    await app.close();
    rmSync(folder, { recursive: true });
  }
}

const both = await Promise.allSettled([today(), native()]);
const failed = both.find((side) => side.status === 'rejected');
if (failed) throw failed.reason;
const [theirs, ours] = both.map((side) => side.value);
const looks = cases.flatMap(([text, steps]) => steps.flatMap((step, at) => (step === 'look' ? [`${JSON.stringify(text)} ${JSON.stringify(steps.slice(0, at))}`] : [])));
const different = looks.filter((name, at) => {
  const same = JSON.stringify(theirs[at]) === JSON.stringify(ours[at]);
  if (!same) console.log(`${name}\n  today  ${JSON.stringify(theirs[at])}\n  native ${JSON.stringify(ours[at])}`);
  return !same;
});
execFileSync('magick', [join(out, 'spelling-today.png'), join(out, 'spelling-native.png'), '-append', join(out, 'spelling-both.png')]);
console.log(`${looks.length - different.length} of ${looks.length} the same; look at spelling-both.png (today's above)`);
process.exitCode = different.length ? 1 : 0;
