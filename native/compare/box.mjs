// The same keys and mouse in today's message box (Notes, in Chrome) and in the native one
// (app/examples/box.rs), which must leave the same text: node native/compare/box.mjs [part of a
// name] (after: cargo build --features drive --example box)
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startNative, until } from './drive.mjs';
import { startToday } from './today.mjs';

const only = process.argv[2] ?? '';
const plain = 'The quick brown fox jumps over the lazy dog, then it goes back home to sleep for a while. Later on it wakes up and does all of it again, because that is what a quick brown fox does every day of the week, isn\'t it?';
const mixed = 'First line <:cat:12>, **bold** 🎉👨‍👩‍👧 done\n\nสวัสดีครับ วันนี้อากาศดีมาก\nlast one';
const long = Array.from({ length: 30 }, (_, i) => `row ${i}`).join('\n');
const signs = 'one, two -- three (four) "five"... six_7 eight\'s 3.5 x/y: <:cat:12>! <:cat:12> z';
const hebrew = 'שלום לכולם בוקר';
const start = ['ctrl+Home'];
const right = (n) => Array(n).fill('Right');

// [name, text, what's done]. A key by its X name, { type } or { click, double, triple, drag }: from
// the box's corner. Then `|` is typed, which shows where the cursor was and what was selected.
const cases = [
  ...['Left', 'Right', 'Up', 'Down', 'Home', 'End', 'ctrl+Left', 'ctrl+Right', 'ctrl+Up', 'ctrl+Down', 'ctrl+Home', 'ctrl+End', 'BackSpace', 'Delete', 'ctrl+BackSpace', 'ctrl+Delete', 'shift+Return', 'ctrl+a'].flatMap((key) => {
    const extended = /BackSpace|Delete|Return|ctrl\+a/.test(key) ? [] : [key.startsWith('ctrl+') ? key.replace('ctrl+', 'ctrl+shift+') : `shift+${key}`];
    return [key, ...extended].flatMap((one) => [
      [`${one} at the end`, plain, [one]],
      [`${one} at the start`, plain, [...start, one]],
      [`${one} in the middle`, plain, [...start, 'Down', ...right(7), one]],
      [`${one} twice`, mixed, [...start, ...right(9), one, one]],
      [`${one} on the empty line`, mixed, [...start, 'Down', one]],
      [`${one} in Thai`, mixed, [...start, 'Down', 'Down', ...right(4), one]],
      [`${one} from the end of the row`, plain, [...start, 'End', one]],
    ]);
  }),
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16].flatMap((n) => [
    [`ctrl+Right ${n} times over signs`, signs, [...start, ...Array(n).fill('ctrl+Right')]],
    [`ctrl+Left ${n} times over signs`, signs, Array(n).fill('ctrl+Left')],
  ]),
  ...['Left', 'Right', 'BackSpace', 'Delete', 'shift+Left', 'shift+Right', 'Up', 'End'].flatMap((key) => [
    [`${key} before a pill`, mixed, [...start, ...right(11), key]],
    [`${key} on a pill`, mixed, [...start, ...right(12), key]],
    [`${key} after a pill`, mixed, [...start, ...right(13), key]],
  ]),
  ['clicking above the text', mixed, [{ click: [200, 3] }]],
  ['dragging to below the text', plain, [{ drag: [60, 20, 200, -3] }]],
  ['up and down keep the column', mixed, [...start, ...right(8), 'Down', 'Down', 'Down', 'Up', 'Up', 'Up']],
  ['down past a short line', 'a long first line\nab\na long last line', [...start, ...right(9), 'Down', 'Down']],
  ['Left out of a selection', plain, [...start, ...right(5), 'shift+Right', 'shift+Right', 'Left']],
  ['Right out of a selection', plain, [...start, ...right(5), 'shift+Right', 'shift+Right', 'Right']],
  ['Up out of a selection', plain, ['shift+Up', 'Up']],
  ['typing and undoing', plain, [{ type: 'abc def' }, 'ctrl+z']],
  ['redoing', plain, [{ type: 'abc def' }, 'ctrl+z', 'ctrl+y']],
  ['redoing the other way', plain, [{ type: 'abc def' }, 'ctrl+z', 'ctrl+shift+z']],
  ['cutting and pasting', mixed, [...start, 'shift+End', 'ctrl+x', 'ctrl+End', 'ctrl+v']],
  ['copying and pasting', mixed, [...start, 'shift+Down', 'shift+Down', 'ctrl+c', 'ctrl+End', 'ctrl+v']],
  ['copying the old way', mixed, [...start, 'ctrl+shift+Right', 'ctrl+Insert', 'ctrl+End', 'shift+Insert']],
  ['cutting the old way', mixed, [...start, 'ctrl+shift+Right', 'shift+Delete', 'ctrl+End', 'shift+Insert']],
  ['pasting over a selection', plain, [...start, 'ctrl+shift+Right', 'ctrl+c', 'ctrl+a', 'ctrl+v', 'ctrl+v']],
  ['a time typed out', '', [{ type: 'at <t:1766534400:R> ok' }]],
  ['markdown typed', '', [{ type: '**a** `b` ||c||' }, 'Left', 'Left', 'Left', 'BackSpace']],
  ['typing at a pill', mixed, [...start, ...right(11), { type: 'x' }, 'Right', { type: 'y' }]],
  ['clicking in the first row', plain, [{ click: [130, 20] }]],
  ['clicking in the second row', plain, [{ click: [57, 42] }]],
  ['clicking after the text', mixed, [{ click: [500, 20] }]],
  ['clicking after a wrapped row', plain, [{ click: [-12, 20] }]],
  ['clicking below the text', plain, [{ click: [300, -4] }]],
  ['clicking a pill\'s first half', '<:cat:12> and <:cat:12>', [{ click: [14, 20] }]],
  ['clicking a pill\'s second half', '<:cat:12> and <:cat:12>', [{ click: [25, 20] }]],
  ['double-clicking a word', plain, [{ double: [130, 20] }]],
  ['double-clicking Thai', mixed, [{ double: [40, 65] }]],
  ['clicking three times', mixed, [{ triple: [40, 65] }]],
  ['dragging', plain, [{ drag: [60, 20, 200, 42] }]],
  ['dragging back', plain, [{ drag: [200, 42, 60, 20] }]],
  // `dragText`: what's selected already, with Ctrl if there's a third part.
  ['dragging a word on', plain, [{ double: [60, 20] }, { dragText: [60, 20, 200, 42] }]],
  ['dragging a word back', plain, [{ double: [200, 42] }, { dragText: [200, 42, 60, 20] }]],
  ['dragging a word, undone', plain, [{ double: [60, 20] }, { dragText: [60, 20, 200, 42] }, 'ctrl+z']],
  ['dragging a copy', plain, [{ double: [60, 20] }, { dragText: [60, 20, 200, 42], copies: true }]],
  ['dragging a word onto itself', plain, [{ double: [130, 20] }, { dragText: [125, 20, 135, 20] }]],
  ['dragging lines over a line', mixed, [...start, 'shift+Down', 'shift+Down', { dragText: [20, 20, 500, 65] }]],
  ['dragging a pill', '<:cat:12> and more words here', [{ click: [14, 20] }, { dragText: [14, 20, 120, 20] }]],
  ['dragging text to outside the box', plain, [{ double: [60, 20] }, { dragText: [60, 20, 200, -200] }]],
  ['clicking what is selected', plain, ['ctrl+a', { click: [130, 20] }]],
  ['shift and a click', plain, [{ click: [60, 20] }, { shiftClick: [200, 42] }]],
  // Some of these letters are as wide in every font, or far from where the cursor changes places.
  ...['Left', 'Right', 'shift+Left', 'shift+Right', 'ctrl+Left', 'ctrl+Right', 'Home', 'End', 'shift+Home', 'shift+End', 'BackSpace', 'Delete'].flatMap((key) => [
    [`${key} at the start of Hebrew`, hebrew, [...start, key]],
    [`${key} in Hebrew`, hebrew, [...start, 'Left', 'Left', 'Left', key, key]],
    [`${key} at the end of Hebrew`, hebrew, [key]],
  ]),
  ['clicking left of Hebrew', hebrew, [{ click: [2, 20] }]],
  ['clicking right of Hebrew', hebrew, [{ click: [-12, 20] }]],
  ['double-clicking Hebrew', hebrew, [{ double: [30, 20] }]],
  ['clicking after Hebrew in English', 'abc שלום defgh', [{ click: [300, 20] }]],
  ['dragging over Hebrew in English', 'abc שלום defgh', [{ drag: [300, 20, 2, 20] }]],
  ['the end of a long text, scrolled', long, [...start, 'ctrl+End', 'Up', 'Up']],
  ['clicking in a scrolled text', long, ['ctrl+End', { click: [100, 40] }]],
  ['down through a long text, and a click', long, [...start, ...Array(15).fill('Down'), { click: [100, 90] }]],
].filter(([name]) => name.includes(only))
  // How wide Thai letters are depends on the font, and each side picks its own.
  .filter(([name]) => !/^(shift\+|ctrl\+|ctrl\+shift\+)?Down in Thai$/.test(name))
  // Today's box loses the selection there; ours makes it longer.
  .filter(([name]) => name !== 'shift+Right on a pill');

const X_TO_BROWSER = { ctrl: 'Control', shift: 'Shift', Left: 'ArrowLeft', Right: 'ArrowRight', Up: 'ArrowUp', Down: 'ArrowDown', BackSpace: 'Backspace', Return: 'Enter' };
const folder = mkdtempSync(join(tmpdir(), 'voicaw-box-'));
const texts = join(folder, 'texts.json');
writeFileSync(texts, JSON.stringify(cases.map(([, text]) => text)));

async function todayAnswers(tellWidth) {
  const today = await startToday();
  try {
    const { signUp, BASE } = await import('../../e2e/helpers.mjs');
    const { page } = await signUp(today.browser, 'ann');
    await page.goto(`${BASE}/dm/notes`);
    // The custom emoji's picture.
    const picture = '<svg xmlns="http://www.w3.org/2000/svg" width="22" height="22"><rect width="22" height="22"/></svg>';
    await page.route(/emoji/, (route) => (route.request().resourceType() === 'image' ? route.fulfill({ contentType: 'image/svg+xml', body: picture }) : route.fallback()));
    const box = page.locator('#dm-input');
    await box.waitFor();
    await page.waitForLoadState('networkidle');
    await page.evaluate(() => document.fonts.ready);
    const answers = [];
    for (const [, text, steps] of cases) {
      await page.evaluate(async (message) => {
        const { editorFor } = await import('/src/editor/editorRegistry.js');
        const editor = editorFor(document.querySelector('#dm-input'));
        editor.setText(message);
        editor.focus();
      }, text);
      // Typing soon after that would be undone with it.
      if (steps.includes('ctrl+z')) await page.waitForTimeout(600);
      await box.click({ position: { x: 3, y: 3 } });
      await page.keyboard.press('Control+End');
      const at = async ([x, y]) => {
        const bounds = await box.boundingBox();
        return [bounds.x + (x < 0 ? bounds.width + x : x), bounds.y + (y < 0 ? bounds.height + y : y)];
      };
      for (const step of steps) {
        // The box hears of a moved cursor a moment after the key.
        await page.evaluate(() => new Promise((resolve) => { requestAnimationFrame(() => setTimeout(resolve)); }));
        if (typeof step === 'string') await page.keyboard.press(step.split('+').map((key) => X_TO_BROWSER[key] ?? key).join('+'));
        else if (step.type) await page.keyboard.type(step.type);
        else if (step.click) await page.mouse.click(...await at(step.click));
        else if (step.double) await page.mouse.dblclick(...await at(step.double));
        else if (step.triple) await page.mouse.click(...await at(step.triple), { clickCount: 3 });
        else if (step.shiftClick) {
          await page.keyboard.down('Shift');
          await page.mouse.click(...await at(step.shiftClick));
          await page.keyboard.up('Shift');
        } else {
          // Else it's another click of the one that selected it.
          if (step.dragText) await new Promise((resolve) => { setTimeout(resolve, 600); });
          const way = step.drag ?? step.dragText;
          await page.mouse.move(...await at(way.slice(0, 2)));
          await page.mouse.down();
          if (step.copies) await page.keyboard.down('Control');
          await page.mouse.move(...await at(way.slice(2)), { steps: 10 });
          await page.mouse.up();
          if (step.copies) await page.keyboard.up('Control');
        }
      }
      await page.evaluate(() => new Promise((resolve) => { requestAnimationFrame(() => setTimeout(resolve)); }));
      await page.keyboard.type('|');
      // Narrower than while it's empty: there's a Send button now.
      if (!answers.length) tellWidth((await box.boundingBox()).width);
      answers.push(await page.evaluate(async () => {
        const { editorFor } = await import('/src/editor/editorRegistry.js');
        return editorFor(document.querySelector('#dm-input')).getText();
      }));
    }
    return answers;
  } finally {
    await today.close();
  }
}

async function nativeAnswers(width) {
  const app = await startNative({ program: 'examples/box', args: [texts], size: { width: Math.round(width) + 40, height: 400 } });
  try {
    const answers = [];
    for (const [name, , steps] of cases) {
      await app.key('F5');
      await app.key('ctrl+End');
      const at = async ([x, y]) => {
        // What's clicked is what was drawn.
        await new Promise((resolve) => { setTimeout(resolve, 400); });
        const bounds = await app.place('box');
        return [bounds[0] + (x < 0 ? bounds[2] + x : x), bounds[1] + (y < 0 ? bounds[3] + y : y)];
      };
      for (const step of steps) {
        if (typeof step === 'string') await app.key(step);
        else if (step.type) await app.type(step.type);
        else if (step.click) await app.click(await at(step.click));
        else if (step.double) await app.doubleClick(await at(step.double));
        else if (step.triple) await app.tripleClick(await at(step.triple));
        else if (step.shiftClick) await app.click(await at(step.shiftClick), 1, 'shift');
        else {
          // Else it's another click of the one that selected it.
          if (step.dragText) await new Promise((resolve) => { setTimeout(resolve, 600); });
          const way = step.drag ?? step.dragText;
          await app.drag(await at(way.slice(0, 2)), await at(way.slice(2)), 0, step.copies ? 'ctrl' : '');
        }
      }
      await app.type('|');
      await app.key('F6');
      const said = () => app.log().split('\n').filter((line) => line.startsWith('text '));
      await until(`the text after "${name}"`, () => said().length > answers.length);
      answers.push(JSON.parse(said()[answers.length].slice(5)));
    }
    return answers;
  } finally {
    await app.close();
  }
}

try {
  let tellWidth;
  const width = new Promise((resolve) => { tellWidth = resolve; });
  const asked = todayAnswers(tellWidth);
  // Both to their end, or one that failed would leave the other's programs running.
  const both = await Promise.allSettled([asked, Promise.race([width, asked]).then(nativeAnswers)]);
  const failed = both.find((side) => side.status === 'rejected');
  if (failed) throw failed.reason;
  const [today, native] = both.map((side) => side.value);
  let wrong = 0;
  cases.forEach(([name], i) => {
    if (today[i] === native[i]) return;
    wrong += 1;
    console.log(`${name}\n  today  ${JSON.stringify(today[i])}\n  native ${JSON.stringify(native[i])}`);
  });
  console.log(`${cases.length - wrong} of ${cases.length} the same`);
  if (wrong) process.exitCode = 1;
} finally {
  rmSync(folder, { recursive: true });
}
