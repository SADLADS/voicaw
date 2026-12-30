// Menus, dialogs and the like of app/examples/pieces.rs, used as a person would, and beside them the same drawn by Chrome with
// today's stylesheets: node native/compare/pieces.mjs <folder for the pictures> [themes, all six by default]
// PARTS="layout look" does only those.
// (after: cargo build --features drive --example pieces, with LANG=en_GB.UTF-8 TZ=UTC)
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import { WebSocketServer } from 'ws';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, startNative, until } from './drive.mjs';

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
// All to their end, so that each closes what it started.
const all = async (parts) => { for (const { reason } of await Promise.allSettled(parts)) if (reason) throw reason; };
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

/** Answers as Voicaw does, for as long as it's there: anybody may connect, and one address is broken. */
async function pretend(port = 0) {
  const asked = [];
  const http = createServer((request, response) => {
    asked.push(request.url);
    const isBroken = request.url.startsWith('/api/broken');
    response.writeHead(isBroken ? 500 : 200, { 'content-type': 'application/json' });
    response.end(JSON.stringify(isBroken ? { error: 'Internal server error' } : {}));
  });
  const sockets = new WebSocketServer({ server: http });
  await new Promise((resolve, reject) => { http.on('error', reject); http.listen(port, '127.0.0.1', resolve); });
  const stop = () => new Promise((resolve) => {
    for (const one of sockets.clients) one.terminate();
    sockets.close();
    http.close(resolve);
    http.closeAllConnections();
  });
  return { stop, asked, sockets, port: http.address().port };
}

const clipboard = (display) => execFileSync('python3', ['-c', "import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.clipboard_get(type='UTF8_STRING'), end='')"], { env: { ...process.env, DISPLAY: display } }).toString();

async function useErrors() {
  let server = await pretend();
  const { port } = server;
  const app = await startNative({ program, args: ['dark', `127.0.0.1:${port}`], size, display: ':89' });
  try {
    const count = (what) => linesOf(app).filter((line) => line === what).length;
    const said = (what, times = 1) => until(`"${what}"`, () => count(what) === times);
    await app.click('fix-list');
    await said('picked retry of the list');
    await app.key('b');
    await app.place('failed');
    await app.click('fix');
    await said('picked retry of the pane');
    const [, before] = await settled(app, 'fix');
    await app.click('details');
    await app.click('copy');
    const [, after] = await settled(app, 'fix');
    if (after >= before) throw new Error('The details are not there');
    const copied = clipboard(app.display);
    if (!/^500 · GET \/broken · \d\d\/\d\d\/\d{4}, \d\d?:\d\d:\d\d$/.test(copied)) throw new Error(`Copied: ${copied}`);
    ok('what could not be loaded tries again, and has details to copy, without what was asked after the ?');

    await app.key('r');
    await app.click('toast-retry');
    await said('picked retry of the toast');
    await app.gone('toast');
    const stack = async (keys) => { for (const key of keys) await app.key(key); return (await settled(app, 'toast'))[1]; };
    const alone = await stack(['t']);
    const started = Date.now();
    if (await stack(['t', 't', 't']) !== alone) throw new Error('The last one is not at the bottom');
    await app.gone('toast');
    const stayed = Date.now() - started;
    if (stayed < 5000 || stayed > 8500) throw new Error(`Toasts stay ${stayed} ms`);
    await app.key('t');
    const [toastX, toastY, toastWidth, toastHeight] = await settled(app, 'toast');
    await app.click([toastX + toastWidth - 20, toastY + toastHeight / 2]);
    await until('the toast to go at once', () => !app.has('toast'), 1000);
    ok('a toast tries again, and goes by itself, or with its ×');

    // Nobody's connected: only a request says so, and only another that it's back.
    await server.stop();
    await app.key('c');
    await said('picked answer false', 2);
    await app.place('strip');
    server = await pretend(port);
    await app.gone('strip');
    if (server.asked.length !== 1) throw new Error(`It asked for ${server.asked}`);
    await said('picked retry of the pane', 2);
    ok('the strip notices by itself that the server answers again');

    await app.key('l');
    await until('a connection', () => server.sockets.clients.size === 1);
    await server.stop();
    await new Promise((resolve) => setTimeout(resolve, 1200));
    if (app.has('strip')) throw new Error('It flashes');
    await app.place('strip');
    ok('the strip shows after a moment without the server');
    await app.key('o');
    await app.key('c');
    await said('picked answer false', 3);
    if (app.has('toast')) throw new Error('A toast says it as well');
    await app.place('failed');
    server = await pretend(port);
    await app.click('try-now');
    await until('a connection again', () => server.sockets.clients.size === 1, 1500);
    await app.gone('strip');
    await said('picked retry of the pane', 3);
    ok('Try now connects at once, the strip goes, and what failed tries again by itself');
  } finally {
    await app.close();
    await server.stop();
  }
}

async function useLayout() {
  const app = await startNative({ program, args: ['dark', 'layout'], size, title: 'Friends', display: ':88' });
  try {
    const count = (what) => linesOf(app).filter((line) => line === what).length;
    const said = (what, times = 1) => until(`"${what}"`, () => count(what) === times)
      .catch((error) => { throw new Error(`${error.message}; it said:\n${linesOf(app).join('\n')}`); });
    const title = (wanted) => until(`the title "${wanted}"`, () => {
      const tree = execFileSync('xwininfo', ['-root', '-children'], { env: { ...process.env, DISPLAY: app.display } }).toString();
      return tree.includes(`"${wanted}"`);
    });
    await app.key('a');
    await said('picked a on Friends');
    await title('Friends');
    await app.click('direct');
    await app.key('b');
    await said('picked b on Direct(2)');
    await title('Direct Messages');
    await app.click('guild');
    await title('Voicaw');
    await app.key('c');
    await said('picked c on Guild { guild: 7, channel: Some(9) }');
    ok('a page has the keyboard once it is open, and the window its title, without who it is with');

    await app.click('back');
    await app.key('d');
    await said('picked d on Direct(2)');
    await app.click('page', 8);
    await app.key('e');
    await said('picked e on Friends');
    await app.click('back');
    await app.key('e');
    await said('picked e on Friends', 2);
    await app.click('page', 9);
    await app.click('forward');
    await app.key('f');
    await said('picked f on Guild { guild: 7, channel: Some(9) }');
    await app.click('bird');
    await app.key('g');
    await said('picked g on Direct(2)');
    ok("back and forward, with the mouse's own buttons too, and the bird goes back to the last conversation");

    await app.click('ask');
    await app.place('confirm');
    await app.click('page', 8);
    await app.gone('confirm');
    await app.key('h');
    await said('picked h on Guild { guild: 7, channel: Some(9) }');
    ok('a dialog goes with its page');

    const width = async () => (await settled(app, 'list'))[2];
    const wide = async (wanted) => { const is = await width(); if (is !== wanted) throw new Error(`The list is ${is} wide, not ${wanted}`); };
    await wide(260);
    // Its middle's on the edge of a pixel.
    const dragTo = async (x) => { const [left] = await settled(app, 'list-edge'); await app.drag([left + 3, 200], [x, 300]); };
    await dragTo(302);
    await wide(230);
    await dragTo(700);
    await wide(328);
    await app.resize({ width: 1000, height: size.height });
    await wide(328);
    await dragTo(990);
    await wide(420);
    await app.resize(size);
    await wide(328);
    await app.resize({ width: 1000, height: size.height });
    await wide(420);
    await app.key('i');
    await said('picked i on Guild { guild: 7, channel: Some(9) }');
    await app.doubleClick('list-edge');
    await wide(260);
    ok("the list's edge is dragged, as far as the page has room, and a double click puts it back");
    for (let tries = 0; tries < 12; tries += 1) {
      await app.key('shift+Tab');
      await app.key('Right');
      if (await width() !== 260) break;
    }
    await wide(270);
    await app.key('Home');
    await wide(200);
    await app.key('End');
    await wide(420);
    await app.key('Left');
    await wide(410);
    ok('the keyboard moves it too');
  } finally {
    await app.close();
  }
}

async function useScrolling() {
  const app = await startNative({ program, args: ['dark', 'layout'], size, title: 'Friends', display: ':86' });
  try {
    /** How far down it is, once it's come to rest. */
    const down = async (name, top) => top - (await settled(app, name))[1];
    const is = async (name, top, wanted, about = 0) => {
      const now = await down(name, top);
      if (Math.abs(now - wanted) > about) throw new Error(`${name} is ${now} down, not ${wanted}`);
    };
    const [, top] = await settled(app, 'friends');
    const places = [];
    await app.wheel([150, 200], 1);
    const ends = Date.now() + 260;
    while (Date.now() < ends) { places.push(top - (await app.place('friends'))[1]); await new Promise((resolve) => setTimeout(resolve, 5)); }
    const between = new Set(places.filter((at) => at > 0 && at < 120)).size;
    if (between < 4) throw new Error(`It does not glide: ${places}`);
    await is('friends', top, 120);
    await app.wheel([150, 200], 3);
    await is('friends', top, 480);
    await app.wheel([150, 200], -40);
    await is('friends', top, 0);
    ok('the wheel glides, a notch as far as in Chrome, and stops at the ends');

    // The list: 40 rows of 34 in what is left of the window; its bar is at its right.
    const seen = size.height - 32 - 68;
    const furthest = 40 * 34 - seen;
    const bar = 72 + 260 - 5;
    const way = seen - 24;
    const long = way * seen / (40 * 34);
    await app.drag([bar, 32 + 12 + 10], [bar, 32 + 12 + 10 + 50]);
    await is('friends', top, 50 * furthest / (way - long), 1);
    await app.drag([bar, 32 + 12 + 60], [bar, 700]);
    await is('friends', top, furthest, 1);
    await app.click([bar, 32 + 6]);
    await is('friends', top, furthest - 40, 1);
    await app.click([bar, 32 + 20]);
    await is('friends', top, furthest - 40 - seen * .875, 1);
    ok("the bar's handle is dragged, beside it goes a page, and its arrows a little");

    await app.click('ask');
    await app.place('confirm');
    await app.wheel([150, 200], 3);
    await is('friends', top, furthest - 40 - seen * .875, 1);
    await app.key('Escape');
    await app.gone('confirm');
    ok('nothing scrolls behind a dialog');

    await app.wheel([150, 200], -40);
    await is('friends', top, 0);
    await app.click('guild');
    const [, longTop] = await settled(app, 'long');
    await app.wheel([600, 200], 1);
    await is('long', longTop, 120);
    await is('friends', top, 0);
    ok('only what is under the pointer scrolls');
    for (const [key, wanted] of [['Down', 160], ['Next', 510], ['End', 3600], ['Prior', 3250], ['Up', 3210], ['Home', 0]]) {
      await app.key(key);
      await is('long', longTop, wanted, 1);
    }
    ok('the keyboard scrolls what it is in');
  } finally {
    await app.close();
  }
}

async function fill(app) {
  await app.click('line');
  await app.type('ann');
  await app.click('secret');
  await app.type('secret pass');
  await app.click('lines');
  await app.type('One line');
  await app.key('Return');
  await app.type('and another');
}

async function useForms() {
  const app = await startNative({ program, args: ['dark', 'form'], size, display: ':85' });
  const lines = () => app.log().split('\n').filter((line) => /^(line|secret|lines|last) "|^(submitted|ticked|forgot)/.test(line));
  const said = async (line) => { await until(`"${line}", not "${lines().at(-1)}"`, () => lines().at(-1) === line, 5000); };
  try {
    await fill(app);
    await said('lines "One line\\nand another"');
    ok('a field of each kind takes what is typed');
    await app.key('shift+Tab');
    await app.type('new');
    await said('secret "new"');
    await app.key('Return');
    await said('submitted secret');
    await app.key('ctrl+a');
    await app.key('ctrl+c');
    await app.key('shift+Tab');
    await app.key('End');
    await app.key('ctrl+v');
    await app.type('!');
    await said('line "ann!"');
    ok('Tab selects what is in one, Enter submits, and a password is not copied');
    await app.type('x'.repeat(60));
    await said(`line "ann!${'x'.repeat(28)}"`);
    await app.key('Home');
    await app.type('b');
    await app.key('BackSpace');
    await app.key('Delete');
    await said(`line "nn!${'x'.repeat(28)}"`);
    ok('no more than fits');
    const [, , , high] = await app.place('lines');
    const [x, y, wide] = await settled(app, 'lines');
    await app.drag([x + wide - 5, y + high - 5], [x + wide - 5, y + high + 45]);
    const [, , , higher] = await settled(app, 'lines');
    await app.drag([x + wide - 5, y + higher - 5], [x + wide - 5, y - 60]);
    const [, , , lowest] = await settled(app, 'lines');
    // Inside the line round it.
    if (high !== 88 || higher !== 138 || lowest !== 70) throw new Error(`${high}, ${higher}, ${lowest} high`);
    ok('the one of several lines is made higher and lower by its corner');
    const [left, up] = await settled(app, 'agree');
    await app.click([left + 40, up + 10]);
    await said('ticked true');
    await app.key('space');
    await said('ticked false');
    await app.key('Tab');
    await app.key('Tab');
    await app.key('Return');
    await said('forgot');
    ok('the box is ticked by its words and with Space, and the link in them has a stop of its own');
  } finally {
    await app.close();
  }
}

// Bootstrap's in a layer under the others, as in bootstrap.css.
const bootstrap = `<style>@layer bootstrap {${readFileSync(join(root, 'node_modules/bootstrap/dist/css/bootstrap.min.css'), 'utf8').replace(/^@charset[^;]*;/, '')}}</style>`;
const styles = bootstrap + ['node_modules/@fontsource-variable/figtree/index.css', 'client/src/assets/css/twemoji-font.css', 'client/src/assets/css/voicaw.css', 'client/src/assets/css/guilds.css', 'client/src/assets/css/login.css', 'client/src/assets/css/recovery.css', 'client/src/assets/css/christmas.css', 'client/src/assets/css/halloween.css']
  .map((file) => `<style>${readFileSync(join(root, file), 'utf8').replaceAll('./files/', `file://${root}/node_modules/@fontsource-variable/figtree/files/`).replaceAll('../fonts/', `file://${root}/client/src/assets/fonts/`)
    // A mask from another file isn't allowed there.
    .replace(/'\.\.\/images\/([\w-]+\.svg)'/g, (_, name) => `"data:image/svg+xml;base64,${readFileSync(join(root, 'client/src/assets/images', name)).toString('base64')}"`)}</style>`).join('');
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
    <div class="vc-dialog-actions"><button class="btn btn-secondary btn-sm">Cancel</button><button class="btn btn-danger btn-sm">Delete</button></div></div></div>
  <div id="errors" style="position:absolute;inset:32px 0 0;display:none;flex-direction:column">
    <div class="connection-strip"><span class="connection-strip-dot" style="animation:none"></span><span class="connection-strip-text"><strong>Can't reach Voicaw.</strong> <span>Trying again…</span></span><button class="connection-strip-button">Try now</button></div>
    <div style="flex:1;display:flex;min-height:0"><div style="width:260px"><div class="inline-error">${icon('triangle-exclamation')}<div class="inline-error-body"><div class="inline-error-title">Couldn't load your conversations</div><div class="inline-error-text">Voicaw took too long to answer.</div><button class="inline-error-retry">Try again</button></div></div></div>
      <div style="flex:1;display:flex"><div class="error-state"><span class="error-state-icon danger">${icon('triangle-exclamation')}</span><h3 class="error-state-title">Couldn't load your messages</h3><p class="error-state-text">Something went wrong on Voicaw's side. Try again in a moment.</p>
        <div class="error-state-actions"><button class="error-state-button">${icon('rotate-right')}Try again</button><button class="error-state-link">Details</button></div></div></div></div>
    <div class="toast-stack"><div class="toast" style="animation:none;display:flex"><span class="toast-icon">${icon('triangle-exclamation')}</span><div class="toast-body"><div class="toast-title">Couldn't pin that message</div><div class="toast-text">Something went wrong on Voicaw's side. Try again in a moment. <span style="font-family:'Voicaw Twemoji'">😿</span></div></div><button class="toast-retry">Try again</button><button class="toast-close">×</button></div></div></div>
  <div id="layout" style="position:absolute;inset:32px 0 0;display:none;--vc-app-height:${size.height - 32}px"><div class="sidebar-wrapper"><div class="sidebar-columns"><div class="sidebar d-flex flex-column align-items-center" style="width:72px"><div class="nav-item active"><span class="dot"></span><a class="rail-bird"><span class="rail-logo"></span></a></div></div>
    <div style="width:var(--vc-sidebar-width);overflow-y:auto">${['friends', 'direct', 'bot', 'guild', ...Array.from({ length: 36 }, (_, n) => `row ${n}`)].map((name) => `<div style="height:34px;padding:0 16px">${name}</div>`).join('')}</div></div><div style="height:52px;margin:8px;border-radius:8px;background:var(--vc-bg-elevated)"></div></div>
    <div style="flex:1;background:var(--vc-bg-elevated)">Ask</div></div>
  <div id="form" class="login-page" style="position:absolute;inset:32px 0 0;padding:40px 0 0 100px;display:none;background:var(--vc-bg-base)"><div style="width:322px;color:var(--vc-fg)"><input class="form-control mb-2" value="ann"><input type="password" class="form-control mb-2" value="secret pass"><textarea class="form-control mb-2 register-reason" rows="3">One line
and another</textarea><input class="form-control mb-2" placeholder="Untouched">
    <label class="register-terms"><input type="checkbox" checked> I agree to the <a href="https://voicaw.com/terms/">terms of use</a> and I'm 13 or over</label><button class="link-button">Forgot password?</button></div></div>`;

async function look() {
  const folder = mkdtempSync(join(tmpdir(), 'voicaw-pieces-'));
  const browser = await launchChrome(BARS);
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
      await today.evaluate(() => { document.querySelector('#dialog').remove(); document.querySelector('#errors').style.display = 'flex'; });
      await today.screenshot({ path: picture('today', 'errors') });
      await today.evaluate(() => { document.querySelector('#errors').remove(); document.querySelector('#layout').style.display = 'flex'; });
      await today.screenshot({ path: picture('today', 'layout') });
      await today.evaluate(() => { document.querySelector('#layout').remove(); document.querySelector('#form').style.display = 'flex'; });
      await today.screenshot({ path: picture('today', 'form') });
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
      const server = await pretend();
      const errors = await startNative({ program, args: [theme, `127.0.0.1:${server.port}`, 'still'], size, display: `:${91 + at}` });
      try {
        await errors.key('b');
        await errors.place('failed');
        await server.stop();
        // The strip, and what's wrong with this one stays.
        await errors.key('n');
        await errors.place('strip');
        await errors.key('r');
        await settled(errors, 'toast');
        await errors.move([5, 5]);
        await errors.picture(picture('native', 'errors'));
      } finally {
        await errors.close();
      }
      const form = await startNative({ program, args: [theme, 'form', 'still'], size, display: `:${91 + at}` });
      try {
        await fill(form);
        const [left, up] = await settled(form, 'agree');
        await form.click([left + 40, up + 10]);
        await form.move([700, 460]);
        await form.click([700, 460]);
        await form.picture(picture('native', 'form'));
        await form.click('last');
        await form.key('Tab');
        await form.key('Tab');
        await form.picture(picture('ring', 'form'));
      } finally {
        await form.close();
      }
      const layout = await startNative({ program, args: [theme, 'layout', 'still'], size, title: 'Friends', display: `:${91 + at}` });
      try {
        await layout.move([740, 460]);
        await layout.picture(picture('native', 'layout'));
        await layout.click('bot');
        await layout.move([740, 460]);
        await layout.picture(picture('turned', 'layout'));
        await layout.click('guild');
        await layout.move('bird');
        await layout.picture(picture('under', 'layout'));
      } finally {
        await layout.close();
      }
      for (const what of ['menu', 'dialog', 'errors', 'layout']) {
        const [ours, theirs, both] = ['native', 'today', 'both'].map((name) => picture(name, what));
        console.log(`${both}: ${sideBySide(ours, theirs, both).toFixed(1)}% differs`);
      }
    };
    // Three at a time.
    for (let from = 0; from < themes.length; from += 3) await all(themes.slice(from, from + 3).map(one));
  } finally {
    await browser.close();
    rmSync(folder, { recursive: true });
  }
}

const parts = { menus: useMenus, dialogs: useDialogs, errors: useErrors, layout: useLayout, scrolling: useScrolling, forms: useForms, look };
const wanted = process.env.PARTS?.split(' ') ?? Object.keys(parts);
// How smoothly it glides can't be seen beside the others: they all draw without a graphics card here.
if (wanted.includes('scrolling')) await parts.scrolling();
await all(wanted.filter((part) => part !== 'scrolling').map((part) => parts[part]()));
