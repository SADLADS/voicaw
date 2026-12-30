// A PDF's pages in the window (app/src/pdf): scrolling, zooming, and one that never finishes drawing.
//   cargo build --release -p voicaw-app --features drive --example pdf
//   node compare/pdf.mjs [folder for the pictures] [a PDF of your own, only for the pictures]
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { startNative, until } from './drive.mjs';

const [out, own] = process.argv.slice(2);
const data = (name) => fileURLToPath(new URL(`../vectors/data/${name}.pdf`, import.meta.url));

async function open(file, check) {
  const app = await startNative({ program: '../release/examples/pdf', args: [file] });
  const picture = (name) => out && app.picture(join(out, `pdf-${name}.png`));
  /** What it says when asked, once all that's seen is drawn. */
  const where = async () => {
    const before = app.log().length;
    await app.key('x');
    return until('where it is', () => app.log().slice(before).match(/on page (\d+) at (\d+)%.*\n/)?.slice(1, 3).join(' at '));
  };
  const is = (wanted) => until(wanted, async () => (await where()) === wanted);
  const sharp = () => app.log().split('bench pdf-sharp').length - 1;
  /** Does it, and waits until something new was drawn for it. */
  const drawn = async (act, ms = 3000) => {
    const before = sharp();
    await act();
    await until('the pages to be drawn', () => sharp() > before, ms);
  };
  try {
    await check({ app, picture, is, drawn, sharp });
  } finally {
    await app.close();
  }
}

if (own) {
  await open(own, async ({ app, picture, drawn }) => {
    await drawn(() => {});
    await picture('own');
    await drawn(() => app.wheel([300, 300], -2, 'ctrl'));
    await picture('own-zoomed');
  });
  process.exit();
}

await open(data('pages'), async ({ app, picture, is, drawn }) => {
  await drawn(() => {});
  await is('1 at 125');
  await picture('first');
  await app.wheel([500, 400], 12);
  await is('2 at 125');
  await drawn(() => app.key('End'));
  await is('12 at 125');
  await drawn(() => app.key('f'));
  // The whole page: (750 - 5) of the window's pixels for 842 points.
  await is('12 at 66');
  await picture('whole');
  // Around the mouse, both ways, and never beyond 500%.
  await drawn(() => app.wheel([400, 200], -1, 'ctrl'));
  await is('12 at 109');
  await picture('zoomed');
  await drawn(() => app.wheel([400, 200], 1, 'ctrl'));
  await is('12 at 66');
  await drawn(() => app.wheel([400, 200], -9, 'ctrl'));
  await is('12 at 500');
  await picture('biggest');
  // Fits again when the window's smaller, still on the same page.
  await drawn(() => app.key('a'));
  await drawn(() => app.resize({ width: 700, height: 750 }));
  // Beside the bar, as PDF.js has it: (700 - 10 - 40) of the window's pixels for 595 points.
  await is('12 at 82');
  await app.resize({ width: 1100, height: 750 });
  await is('12 at 125');
  // By the bar's handle: 32 long, at the top of the last page.
  await drawn(() => app.drag([1095, 693], [1095, 5]));
  await is('1 at 125');
  await drawn(() => app.drag([1095, 40], [1095, 375]));
  await is('6 at 125');
  // The next page may be drawn already.
  await app.wheel([500, 400], 9);
  await is('7 at 125');
});

await open(data('stuck'), async ({ app, picture, drawn, is, sharp }) => {
  // Its first page may take 20 seconds. The last is drawn at once.
  await is('1 at 125');
  if (sharp()) throw new Error('"stuck" drew its first page');
  await drawn(() => app.key('End'), 1500);
  await is('3 at 125');
  await picture('after-stuck');
});
console.log('pdf: all good');
