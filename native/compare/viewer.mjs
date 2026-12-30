// Pictures by themselves, and what can be done with them, in the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive --bins
//   node compare/viewer.mjs <folder for pictures> [themes, or all] [--pictures: only those | --does: none]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { desktop, used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-viewer-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const given = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = process.argv.includes('--does') ? [] : given[0] === 'all' ? THEMES : given.length ? given : ['dark', 'light'];
const BAR = 32;
const HEIGHT = SIZE.height - BAR;
/** The middle of the room for a picture, with others under it. */
const MIDDLE = [SIZE.width / 2, BAR + 54 + (HEIGHT - 54 - 76) / 2];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

// What opens a browser only says what it would have opened.
const programs = mkdtempSync(join(tmpdir(), 'voicaw-programs-'));
const links = join(programs, 'links');
writeFileSync(links, '');
writeFileSync(join(programs, 'xdg-open'), `#!/bin/sh\nprintf '%s\\n' "$1" >> '${links}'\n`);
chmodSync(join(programs, 'xdg-open'), 0o755);
process.env.PATH = `${programs}${delimiter}${process.env.PATH}`;
const lastLink = () => readFileSync(links, 'utf8').trim().split('\n').pop();

const make = (name, ...args) => { execFileSync('convert', [...args, join(out, name)]); return join(out, name); };
// Its left half is red and its right one blue, with a green dot a quarter from the left and the top.
const wide = make('wide.png', '-size', '1500x2000', 'xc:#ff0000', 'xc:#0000ff', '+append', '-fill', '#00ff00', '-draw', 'rectangle 725,475 775,525');
const high = make('high.png', '-size', '200x300', 'xc:#ffcc00');
const moving = make('moving.gif', '-size', '300x200', '-delay', '20', '-loop', '0', 'xc:#ff00ff', 'xc:#00ffff');

const portal = await desktop();
const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');
try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const { page } = ann;
  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  await openChat(page, ben.id);
  const picks = async (files) => {
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.click('.attach-button').then(() => page.click('text=Upload a file'))]);
    await chooser.setFiles(files);
  };
  await picks([wide, high, moving]);
  await send(page, 'Three of them');
  await picks([high]);
  await send(page, 'And one');
  await page.waitForFunction(() => {
    const all = [...document.querySelectorAll('[data-msg-id] img.attachment-media')];
    return all.length === 4 && all.every((one) => one.complete && /^\d+$/.test(one.closest('[data-msg-id]').dataset.msgId));
  }, null, { timeout: 20000 });

  // The first two are above what's seen.
  /** Where the nth picture is in the native window, as it's in today's page: in the middle of what's seen of it. */
  const where = async (at) => {
    const box = await page.locator('[data-msg-id] img.attachment-media').nth(at).boundingBox();
    const top = Math.max(box.y, 70);
    return [box.x + box.width / 2, BAR + (top + Math.min(box.y + box.height, HEIGHT - 80)) / 2];
  };
  const id = (at) => page.locator('[data-msg-id] img.attachment-media').nth(at).evaluate((one) => one.closest('[data-msg-id]').dataset.msgId);

  const WHAT = ['several', 'zoomed', 'one', 'menu'];
  const shown = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.reload();
    await page.waitForFunction(() => { const all = [...document.querySelectorAll('img.attachment-media')]; return all.length === 4 && all.every((one) => one.complete); });
    const shot = async (what) => {
      await rest(500);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
    };
    const look = async (at) => {
      await page.locator('img.attachment-media').nth(at).click();
      await page.waitForFunction(() => document.querySelector('.image-viewer-image')?.complete);
      await page.mouse.move(20, 300);
    };
    await look(2);
    for (let to = 0; to < 2; to += 1) await page.keyboard.press('ArrowLeft');
    await shot('several');
    await page.mouse.move(MIDDLE[0], MIDDLE[1] - BAR);
    await page.keyboard.press('+');
    await page.keyboard.press('+');
    await page.mouse.move(20, 300);
    await shot('zoomed');
    await page.keyboard.press('Escape');
    await page.waitForSelector('.image-viewer', { state: 'detached' });
    await look(3);
    await shot('one');
    await page.mouse.click(SIZE.width / 2, MIDDLE[1] - BAR, { button: 'right' });
    await page.waitForSelector('.context-menu');
    await page.mouse.move(20, 300);
    await shot('menu');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await page.waitForSelector('.image-viewer', { state: 'detached' });
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':99', theme: themes[0] ?? 'dark', bus: portal.address }, async (first, { mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.place(`row ${ben.name}`);
    const env = { ...process.env, DISPLAY: app.display };
    const at = ([x, y]) => [...execFileSync('import', ['-window', 'root', '-crop', `1x1+${Math.round(x)}+${Math.round(y)}`, '+repage', '-depth', '8', 'rgb:-'], { env })].join();
    const [red, blue] = ['255,0,0', '0,0,255'];
    const [left, right] = [[MIDDLE[0] - 60, MIDDLE[1]], [MIDDLE[0] + 60, MIDDLE[1]]];
    const native = (what, theme) => join(out, `${what}-${theme}-native.png`);
    const inChat = async () => {
      await app.place(`row ${ben.name}`);
      await rest(700);
      await app.click(`row ${ben.name}`);
      await app.click('message-box');
      await rest(1200);
    };
    const look = async (at) => {
      await app.click(await where(at));
      await app.place('viewer');
      await app.move([20, 300 + BAR]);
      await rest(600);
    };
    const closes = async (how) => { await how(); await app.gone('viewer'); };
    const seen = async (theme) => {
      const shot = async (what) => { await rest(500); await app.picture(native(what, theme)); };
      await inChat();
      await look(2);
      for (let to = 0; to < 2; to += 1) await app.key('Left');
      await until('the first', () => at(left) === red);
      await shot('several');
      await app.type('++');
      await shot('zoomed');
      await closes(() => app.key('Escape'));
      await look(3);
      await shot('one');
      await app.click([MIDDLE[0], MIDDLE[1]], 3);
      await app.place('menu');
      await app.move([20, 300 + BAR]);
      await shot('menu');
      await app.key('Escape');
      await app.gone('menu');
      await closes(() => app.key('Escape'));
    };
    for (const theme of themes) {
      mine.wear(theme);
      app = await start();
      await Promise.all([shown(theme), seen(theme)]);
      for (const what of WHAT) {
        execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+${BAR}`, '+repage', native(what, theme)]);
        console.log(`  ${what} ${theme}: ${sideBySide(native(what, theme), join(out, `${what}-${theme}-today.png`), join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (process.argv.includes('--pictures')) return;
    if (!themes.length) await inChat();

    /** What's of a colour: how wide and high it is, and where. */
    const place = (colour) => {
      const said = execFileSync('sh', ['-c', `import -window root -crop ${SIZE.width}x${SIZE.height}+0+0 +repage -depth 8 ppm:- | convert - -fuzz 4% -fill black +opaque '${colour}' -trim -format '%wx%h%O' info:`], { env, stdio: ['ignore', 'pipe', 'ignore'] }).toString();
      const [, width, height, x, y] = (said.match(/(\d+)x(\d+)\+(\d+)\+(\d+)/) ?? []).map(Number);
      return width > 1 ? { x, y, width, height, middle: [x + width / 2, y + height / 2] } : null;
    };
    const yellow = '255,204,0';
    const near = (one, other, by = 4) => Math.abs(one - other) <= by;
    const dot = () => place('#00ff00');

    await look(2);
    await app.key('Left');
    await until('the second', () => at(MIDDLE) === yellow);
    await app.key('Right');
    await until('the third to move', async () => at(MIDDLE) === '255,0,255');
    await until('the third to move on', async () => at(MIDDLE) === '0,255,255');
    ok('one that moves does');
    await app.key('Right');
    await rest(200);
    check(['255,0,255', '0,255,255'].includes(at(MIDDLE)), 'there is one after the last');
    await app.click('thumbnail 1');
    await until('the first', () => at(left) === red && at(right) === blue);
    await app.click('next-picture');
    await until('the second', () => at(MIDDLE) === yellow);
    await app.click('previous-picture');
    await until('the first', () => at(left) === red);
    ok('keys, buttons and the small ones go from one to the other');

    // Zoomed where the pointer is, so the dot stays under it. Not at once: what's hardly larger than the room stays in it.
    const before = await until('the dot', dot);
    const wheels = async (where) => { await app.wheel(where, -1); await rest(400); return dot(); };
    let larger = before;
    while (larger.width < before.width * 1.6) larger = await wheels(MIDDLE);
    const nearer = await wheels(larger.middle);
    check(nearer.width > larger.width, 'it is no larger');
    check(near(nearer.middle[0], larger.middle[0]) && near(nearer.middle[1], larger.middle[1]), `the dot went from ${larger.middle} to ${nearer.middle}`);
    ok('the wheel zooms in on what is under the pointer');
    await app.drag(MIDDLE, [MIDDLE[0] + 80, MIDDLE[1] + 50]);
    await rest(200);
    const moved = dot();
    check(near(moved.middle[0], nearer.middle[0] + 80) && near(moved.middle[1], nearer.middle[1] + 50), `dragged by 80 and 50, it went from ${nearer.middle} to ${moved.middle}`);
    ok('dragging moves it');
    await app.click('zoom-reset');
    await rest(400);
    check(near(dot().width, before.width, 1), 'all of it is seen again');
    await app.doubleClick(before.middle);
    await until('it to be as large as it is', () => near(dot()?.width ?? 0, 51, 1));
    await app.doubleClick(MIDDLE);
    await until('all of it', () => near(dot()?.width ?? 0, before.width, 1));
    ok('pressed twice it is as large as it is, and back');
    await app.type('+');
    await until('it to be larger', () => near(dot()?.width ?? 0, before.width * 1.5, 1));
    await app.resize({ width: SIZE.width - 200, height: SIZE.height - 100 });
    await rest(500);
    check(near(dot().width, before.width * 1.5, 1), 'it changes with the window though it was zoomed');
    await app.type('0');
    await rest(400);
    const fitted = dot().width;
    check(fitted < before.width, 'it fits the smaller window');
    await app.resize(SIZE);
    await until('it to fit the window', () => near(dot()?.width ?? 0, before.width, 1));
    ok('it is fitted to the window as that changes, unless it is zoomed');

    await app.drag(MIDDLE, [MIDDLE[0] + 300, MIDDLE[1]]);
    await until('it back in the middle', () => at(left) === red && at(right) === blue);
    await app.drag(MIDDLE, [MIDDLE[0] - 40, MIDDLE[1]]);
    await until('it back in the middle', () => at(left) === red && at(right) === blue);
    await app.drag(MIDDLE, [MIDDLE[0] - 300, MIDDLE[1]]);
    await until('the second', () => at(MIDDLE) === yellow);
    ok('dragged aside far enough, the next one comes');

    await closes(() => app.click([100, MIDDLE[1]]));
    await rest(300);
    check(!app.has('dialog') && !app.has('menu') && app.has('chat-header'), 'what is behind it was pressed');
    ok('pressed beside the picture it closes, and nothing else is pressed');
    await look(2);
    await closes(() => app.click('close-viewer'));
    await look(2);
    await closes(() => app.click(MIDDLE, 8));
    await app.place('chat-header');
    ok('so it does with its button, and by going back, which stays in the chat');

    // Its menu, in the message.
    const choose = async (at, what) => {
      await app.click(await where(at), 3);
      await app.place('menu');
      await app.click(what);
      await app.gone('menu');
    };
    const copied = join(out, 'copied.png');
    const read = "import sys, gi; gi.require_version('Gtk', '3.0'); from gi.repository import Gtk, Gdk; it = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_contents(Gdk.Atom.intern('image/png', False)); open(sys.argv[1], 'wb').write(it.get_data())";
    const paste = () => { execFileSync('python3', ['-c', read, copied], { env: { ...env, GDK_BACKEND: 'x11' }, stdio: 'ignore' }); return execFileSync('identify', ['-format', '%m %wx%h %[pixel:p{5,5}]\n', copied]).toString().trim(); };
    const pasted = async (what) => until(`${what} to be copied`, () => { try { return paste().startsWith(what); } catch { return false; } });
    await choose(3, 'Copy Image');
    await pasted('PNG 200x300');
    await choose(2, 'Copy Image');
    await pasted('PNG 300x200');
    ok('a picture is copied for other programs, and one that moves as its first');
    const saved = join(out, 'saved.gif');
    await choose(2, 'Save Image');
    portal.answer(saved);
    await until('it to be saved', () => existsSync(saved) && readFileSync(saved).equals(readFileSync(moving)));
    ok('and saved as it was');
    await choose(3, 'Open Image');
    const link = new URL(await until('a link', () => lastLink()));
    const { searchParams: asks } = link;
    check(link.pathname === `/dm/${ben.id}` && asks.get('in') === String(ben.id) && asks.get('message') === await id(3) && asks.get('as') === String(ann.id) && /^[^/]+\.bin$/.test(asks.get('image')), `the link is to where it is: ${link.pathname}`);
    check(!link.hash && [...asks.keys()].sort().join() === 'as,image,in,message', 'nothing else is in the link');
    await page.goto(`${WEB}${link.pathname}${link.search}`);
    await page.waitForFunction(() => document.querySelector('.image-viewer-image')?.naturalWidth === 200, null, { timeout: 20000 });
    ok("opened in the browser, today's app shows it, and its key isn't in the link");
    await page.keyboard.press('Escape');

    // The tray's.
    await app.click('message-box');
    await app.click('add');
    await app.click('Upload a file');
    portal.answer([high, wide].join('\t'));
    await app.place('look');
    await rest(1500);
    await app.click('look');
    await app.place('viewer');
    await app.place('thumbnail 2');
    check(!app.has('open-picture'), 'one that is not sent can be opened in the browser');
    await rest(1200);
    check(!app.has('tip'), "the tray's words on it are over it");
    await app.picture(join(out, 'tray.png'));
    await closes(() => app.key('Escape'));
    await app.place('tray');
    ok("the tray's are looked at before they're sent");
  });
} finally {
  await today.close();
  await portal.close();
}
console.log(`Pictures in ${out}`);
