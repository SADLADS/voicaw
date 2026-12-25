// Menus, dialogs and the like of app/examples/pieces.rs, used as a person would, and beside them the same drawn by Chrome with
// today's stylesheets: node native/compare/pieces.mjs <folder for the pictures> [themes, all six by default]
// (after: cargo build --features drive --example pieces)
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { launchChrome } from '../../e2e/helpers.mjs';
import { sideBySide, startNative, until } from './drive.mjs';

const size = { width: 760, height: 480 };
const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const program = 'examples/pieces';
const root = fileURLToPath(new URL('../..', import.meta.url));
// Where a part is once it's come to rest.
async function settled(app, name) {
  let last = '';
  return until(`"${name}" to rest`, async () => {
    const now = await app.place(name);
    if (String(now) === last) return now;
    last = String(now);
    await new Promise((resolve) => setTimeout(resolve, 250));
    return null;
  });
}
const ok = (what) => console.log(`  ok   ${what}`);

const linesOf = (app) => app.log().split('\n').filter((line) => /^(picked|the page)/.test(line));

async function useMenus() {
  const app = await startNative({ program, size });
  try {
    const lines = () => linesOf(app);
    const said = (what, count = 1) => until(`"${what}"`, () => lines().filter((line) => line === what).length === count)
      .catch((error) => { throw new Error(`${error.message}; it said:\n${lines().join('\n')}`); });
    const row = async (menu, y) => { const [x, top] = await settled(app, menu); return [x + 60, top + y]; };
    await app.click([300, 200], 3);
    const [x, y, , height] = await settled(app, 'menu');
    if (x !== 301 || y !== 201) throw new Error(`The menu's at ${x}, ${y}`);
    ok('a right click opens it where the pointer is');
    await app.key('x');
    await app.key('Escape');
    await app.gone('menu');
    if (lines().some((line) => line.includes('hears'))) throw new Error('The page heard a key too');
    await app.key('x');
    await said('the page hears x');
    ok('Escape closes it, and the page has the keyboard again');

    await app.click([300, 200], 3);
    await app.click(await row('menu', 22));
    await said('picked read');
    await app.gone('menu');
    ok('a click picks');
    await app.click([300, 200], 3);
    await app.move(await row('menu', 66));
    const [subX, subY, subWidth] = await settled(app, 'submenu');
    if (subX < x + 200 || subY < y || subY > y + 60) throw new Error(`The submenu's at ${subX}, ${subY}`);
    await app.click(await row('submenu', 60));
    await said('picked For 1 hour');
    await app.gone('menu');
    ok('a submenu opens beside its row, and picks');
    await app.click([300, 200], 3);
    await app.move(await row('menu', 66));
    await settled(app, 'submenu');
    await app.move(await row('menu', 22));
    await app.gone('submenu');
    ok('and closes for another row');
    await app.click(await row('menu', 108));
    await settled(app, 'menu');
    if (lines().includes('picked disabled')) throw new Error('It picked what it may not');
    await app.click(await row('menu', 150));
    await until('what went wrong', async () => (await app.place('menu'))[3] > height + 10);
    ok("one that fails says so in the menu, and one that's off does nothing");
    const before = lines().filter((line) => line === 'the page is pressed').length;
    await app.click([40, 400]);
    await app.gone('menu');
    await said('the page is pressed', before + 1);
    ok('a click elsewhere closes it, and is a click there too');

    await app.click([size.width - 20, size.height - 20], 3);
    const [cornerX, cornerY, width, tall] = await settled(app, 'menu');
    if (cornerX + width > size.width - 7 || cornerY + tall > size.height - 7) throw new Error(`It ends at ${cornerX + width}, ${cornerY + tall}`);
    await app.move([cornerX + 60, cornerY + 66]);
    await until('the submenu on the other side', async () => { const [left] = await settled(app, 'submenu'); return left + subWidth <= cornerX; });
    ok('in a corner it stays in the window, its submenu on the other side');
    await app.key('Escape');
    await app.gone('submenu');
    await app.key('Escape');
    await app.gone('menu');

    await app.click('under');
    if ((await settled(app, 'menu'))[1] !== 95) throw new Error('It is not under the button');
    for (const key of ['Down', 'Down', 'Right']) await app.key(key);
    await settled(app, 'submenu');
    await app.key('Left');
    await app.gone('submenu');
    for (const key of ['Return', 'Down', 'Down', 'Return']) await app.key(key);
    await said('picked Until I turn it back on');
    await app.gone('menu');
    ok('the keyboard does it all too');
    await app.click('under');
    await app.key('Up');
    await app.key('Return');
    await said('picked delete');
    ok('also from the end');
    await app.gone('menu');
    await app.move('under');
    await app.place('tip');
    await app.move([500, 400]);
    await app.gone('tip');
    ok('a tooltip comes and goes');
    await app.click([300, 200], 3);
    await app.place('menu');
    await app.resize({ width: 700, height: 460 });
    await app.gone('menu');
    ok('a menu closes when the window changes size');
  } finally {
    await app.close();
  }
}

async function useDialogs() {
  const app = await startNative({ program, size, display: ':90' });
  try {
    const lines = () => linesOf(app);
    const confirms = () => lines().filter((line) => line === 'picked confirm').length;
    await app.click('ask');
    const [left, top, wide, high] = await settled(app, 'dialog');
    // Inside its border.
    if (wide !== 458 || Math.abs(left * 2 + wide - size.width) > 1 || Math.abs((top - 32) * 2 + high - (size.height - 32)) > 1) throw new Error(`The dialog's at ${left}, ${top}, ${wide} by ${high}`);
    const heard = lines().length;
    await app.key('Return');
    await app.key('x');
    await app.click([left + 40, top + 60]);
    await settled(app, 'dialog');
    if (lines().length !== heard) throw new Error(`Behind the dialog: ${lines().slice(heard)}`);
    ok('a dialog opens in the middle, and what is behind it hears nothing');
    await app.click('confirm');
    await app.place('trouble');
    if (confirms() !== 1) throw new Error('It was not done once');
    ok('one that fails says so in the dialog');
    await app.click('confirm');
    await app.gone('dialog');
    ok('and closes when it is done');
    await app.click('ask');
    await app.click('cancel');
    await app.gone('dialog');
    await app.click('ask');
    await app.click([left - 30, top - 20]);
    await app.gone('dialog');
    await app.click('ask');
    await app.click([left + wide - 32, top + 36]);
    await app.gone('dialog');
    ok('Cancel closes it, and the ×, and a press beside it');
    // To Cancel, the red button, the ×, and round to Cancel.
    await app.click('ask');
    for (const key of ['Tab', 'Tab', 'Tab', 'Return']) await app.key(key);
    await app.gone('dialog');
    await app.click('ask');
    for (const key of ['Tab', 'Tab', 'Tab', 'Tab', 'Tab', 'space']) await app.key(key);
    await until('Space to confirm', () => confirms() === 3);
    await app.place('trouble');
    await app.key('shift+Tab');
    await app.key('Return');
    await app.gone('dialog');
    ok('Tab goes round the dialog, both ways');
    await app.click('ready');
    await app.place('dialog');
    await app.key('Return');
    await until('Enter to confirm', () => confirms() === 4);
    await app.place('trouble');
    await app.key('Escape');
    await app.gone('dialog');
    await app.key('Return');
    await app.place('dialog');
    ok('Enter confirms one that is ready, Escape closes it, and its button has the keyboard again');
    await app.key('Escape');
    await app.gone('dialog');
    await app.click('two');
    await app.click('another');
    await until('Enter to confirm the other', async () => { if (confirms() === 5) return true; await app.key('Return'); return false; });
    await app.place('trouble');
    await app.key('Escape');
    await app.gone('trouble');
    await app.place('another');
    await app.key('Escape');
    await app.gone('dialog');
    ok('Escape closes the dialog on top first');
    await app.click('ask');
    await app.resize({ width: 420, height: 220 });
    const inside = await until('the dialog to fit', async () => {
      const [x, y, width, height] = await settled(app, 'dialog');
      const [, buttonY, , buttonHeight] = await app.place('confirm');
      return x >= 16 && x + width <= 404 && y >= 48 && y + height <= 204 && buttonY + buttonHeight < y + height;
    });
    if (!inside) throw new Error('It is cut off');
    await app.click('confirm');
    await until('it to be done', () => confirms() === 6);
    ok('in a small window it stays inside, with its buttons');
  } finally {
    await app.close();
  }
}

const styles = ['node_modules/bootstrap/dist/css/bootstrap.min.css', 'node_modules/@fontsource-variable/figtree/index.css', 'client/src/assets/css/twemoji-font.css', 'client/src/assets/css/voicaw.css', 'client/src/assets/css/guilds.css']
  .map((file) => `<style>${readFileSync(join(root, file), 'utf8').replaceAll('./files/', `file://${root}/node_modules/@fontsource-variable/figtree/files/`).replaceAll('../fonts/', `file://${root}/client/src/assets/fonts/`)}</style>`).join('');
const icons = JSON.parse(readFileSync(join(root, 'native/assets/icons.json'), 'utf8'));
const icon = (name) => { const [w, h, path] = icons[name]; return `<svg style="height:1em;width:${name === 'chevron-right' ? '.625em' : 'auto'}" viewBox="0 0 ${w} ${h}"><path fill="currentColor" d="${path}"/></svg>`; };
const item = (label, { end = '', hint = '', kind = '', off = '' } = {}) => `<button class="guild-menu-item ${kind}" ${off}><span class="context-menu-label">${label}${hint && `<small>${hint}</small>`}</span>${end}</button>`;
const check = (on) => `<span class="context-menu-check${on ? ' on' : ''}">${on ? icon('check') : ''}</span>`;
const page = (theme) => `<!doctype html><html data-theme="${theme}" data-bs-theme="${['light', 'slack'].includes(theme) ? 'light' : 'dark'}">${styles}
  <style>body { margin: 0; font-family: var(--bs-body-font-family); background: var(--vc-bg-base); } * { transition: none !important; }</style>
  <div id="menus"><div class="guild-menu context-menu" style="left:300px;top:100px">${item('Mark as read', { end: icon('check') })}${item('Mute', { hint: 'Until 18:00', end: icon('chevron-right'), kind: 'open' })}${item("Can't be picked", { end: icon('bell'), off: 'disabled' })}<div class="guild-menu-separator"></div>${item('Fails after a while')}${item('Delete', { end: icon('trash'), kind: 'danger' })}</div>
  <div class="guild-menu context-menu context-submenu" id="sub">${item('For 15 minutes', { end: check(false) })}${item('For 1 hour', { end: check(true) })}${item('Until I turn it back on', { end: check(false) })}</div></div>
  <div class="vc-dialog-backdrop" id="dialog" style="top:32px;display:none"><div class="vc-dialog"><div class="vc-dialog-header"><h5>Delete message</h5><button class="vc-dialog-close">×</button></div>
    <div class="vc-dialog-body"><p>Delete this message? This can't be undone. Everyone who's in the chat will no longer see it. <span style="font-family:'Voicaw Twemoji'">😿</span></p><p class="error-msg">Voicaw can't be reached. Check your connection.</p></div>
    <div class="vc-dialog-actions"><button class="btn btn-secondary btn-sm">Cancel</button><button class="btn btn-danger btn-sm">Delete</button></div></div></div>`;

async function look() {
  const folder = mkdtempSync(join(tmpdir(), 'voicaw-pieces-'));
  const browser = await launchChrome();
  try {
    const one = async (theme, at) => {
      const picture = (name, what = 'menu') => join(out, `${what}-${theme}-${name}.png`);
      writeFileSync(join(folder, `${theme}.html`), page(theme));
      const today = await browser.newPage({ viewport: size });
      await today.goto(`file://${folder}/${theme}.html`);
      await today.evaluate(async () => {
        const row = document.querySelector('.open').getBoundingClientRect();
        document.querySelector('#sub').style.cssText = `left:${row.right + 10}px;top:${row.top - 6}px`;
        const [font] = await document.fonts.load('500 14px "Figtree Variable"', 'a');
        if (!font) throw new Error('No Figtree');
      });
      await today.hover('#sub button:nth-child(3)');
      await today.screenshot({ path: picture('today') });
      await today.evaluate(() => { document.querySelector('#menus').remove(); document.querySelector('#dialog').style.display = ''; });
      await today.mouse.move(5, 5);
      await today.screenshot({ path: picture('today', 'dialog') });
      await today.close();
      const app = await startNative({ program, args: [theme], size, display: `:${91 + at}` });
      try {
        await app.click([300, 100], 3);
        const [x, y] = await settled(app, 'menu');
        await app.move([x + 60, y + 66]);
        const [subX, subY, , height] = await settled(app, 'submenu');
        await app.move([subX + 60, subY + height - 22]);
        await app.picture(picture('native'));
        await app.key('Escape');
        await app.key('Escape');
        await app.gone('menu');
        await app.click('ask');
        await app.click('confirm');
        await app.place('trouble');
        await app.move([5, 60]);
        await app.picture(picture('native', 'dialog'));
        await app.key('shift+Tab');
        await app.picture(picture('ring', 'dialog'));
      } finally {
        await app.close();
      }
      for (const what of ['menu', 'dialog']) {
        const [ours, theirs, both] = ['native', 'today', 'both'].map((name) => picture(name, what));
        console.log(`${both}: ${sideBySide(ours, theirs, both).toFixed(1)}% differs`);
      }
    };
    // Three at a time.
    for (let from = 0; from < themes.length; from += 3) await Promise.all(themes.slice(from, from + 3).map(one));
  } finally {
    await browser.close();
    rmSync(folder, { recursive: true });
  }
}

await Promise.all([useMenus(), useDialogs(), look()]);
