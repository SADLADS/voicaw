// Groups: their page, making one, who's in it, its name and picture, leaving, with the real program against today's server,
// beside today's app. Needs cargo build -p voicaw-app --features drive
//   node compare/groups.mjs <folder for pictures> [themes, or all] [--pictures | --does]
// --pictures: only those. --does: only what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-groups-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const [draws, does] = [!process.argv.includes('--does'), !process.argv.includes('--pictures')];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar, what's compared. */
const PAGE = { x: 72, y: 0, width: SIZE.width - 72, height: HEIGHT };
const DIALOG = { x: 280, y: 0, width: 540, height: HEIGHT };
const PARTS = { page: PAGE, new: DIALOG, add: DIALOG, rename: DIALOG, picture: DIALOG, crop: DIALOG, cut: DIALOG, leave: DIALOG };
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

// Its left half is red, its right one blue, so the middle of it is half and half.
const picture = join(out, 'halves.png');
execFileSync('convert', ['-size', '400x400', 'xc:#ff0000', '-size', '400x400', 'xc:#0000ff', '+append', picture]);
const notes = join(out, 'notes.txt');
writeFileSync(notes, 'not a picture');

const children = [];
/** The dialog that asks which file, on a bus that only this has. */
async function desktop() {
  const bus = spawn('dbus-daemon', ['--session', '--nofork', '--print-address'], { stdio: ['ignore', 'pipe', 'ignore'] });
  children.push(bus);
  const [address] = await once(createInterface({ input: bus.stdout }), 'line');
  const portal = spawn('python3', [fileURLToPath(new URL('portal.py', import.meta.url))], { env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: address }, stdio: ['pipe', 'pipe', 'inherit'] });
  children.push(portal);
  await once(createInterface({ input: portal.stdout }), 'line');
  return { address, answer: (path) => portal.stdin.write(`${path}\n`) };
}

const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');
const asked = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/${path}`, { method, headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid }, body: body && JSON.stringify(body) });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json().catch(() => null);
}, [method, path, body]);
async function newGroup(page, name, others) {
  await page.goto(`${WEB}/dm/friends`);
  await page.click('button[aria-label="New group"]');
  if (name) await page.fill('input[aria-label="Group name"]', name);
  for (const other of others) await page.check(`.user-picker-row:has-text("${other.name}") input`);
  await page.click('button:has-text("Create Group")');
  await page.waitForURL('**/dm/g/**');
  await page.waitForSelector('#dm-input');
  return page.url().split('/').pop();
}

try {
  const portal = await desktop();
  // Whoever's called admin is one here: they see what's reported.
  const [me, ben, cat, dan] = await Promise.all(['admin', 'ben', 'cat', 'dan'].map((name) => signUp(today.browser, name)));
  const { page } = me;
  await makeFriends(me, ben, cat, dan);
  await makeFriends(ben, cat);
  const climbers = await newGroup(page, 'Climbers', [ben, cat]);
  await openChat(cat.page, me.id);
  await cat.page.goto(`${WEB}/dm/g/${climbers}`);
  await ben.page.goto(`${WEB}/dm/g/${climbers}`);
  await ben.page.waitForSelector('#dm-input');
  await send(ben.page, 'Up we go');
  await send(page, 'Not without me');
  ok('some people and a group');

  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  // Its call isn't there yet.
  const hides = '.chat-recipient-header .chat-call-button:not(.group-members-button, .pins-button), .rail-separator, .nav-item:has(.rail-add) { display: none !important; } .pins-button { margin-left: auto !important; }';
  const AWAY = [600, 300];
  const drawn = async (theme) => {
    const shot = async (what) => {
      await page.mouse.move(...AWAY);
      await rest(400);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PARTS[what] });
    };
    const closes = async () => { await page.keyboard.press('Escape'); await page.waitForSelector('.vc-dialog', { state: 'detached' }); };
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/dm/g/${climbers}`);
    await page.addStyleTag({ content: hides });
    await page.waitForSelector('.message-scroller :text("Not without me")');
    await page.waitForSelector('.group-member .status-icon.online');
    await shot('page');
    await page.click('button[aria-label="New group"]');
    await page.check(`.user-picker-row:has-text("${ben.name}") input`);
    await shot('new');
    await closes();
    await page.click('.group-action:has-text("Add people")');
    await shot('add');
    await closes();
    await page.click('.group-action:has-text("Rename")');
    await shot('rename');
    await closes();
    await page.click('.group-action:has-text("Change picture")');
    await shot('picture');
    await page.setInputFiles('.group-dialog input[type="file"]', picture);
    await page.waitForSelector('.image-cropper-frame img');
    for (let at = 0; at < 2; at += 1) await page.click('button[aria-label="Zoom in"]');
    await shot('crop');
    await page.click('.image-cropper button:has-text("Apply")');
    await page.waitForSelector('.group-picture-edit img');
    await shot('cut');
    await closes();
    await page.click('.group-action:has-text("Leave group")');
    await shot('leave');
    await closes();
  };

  /** What the server says of cat's keys. */
  let keys = 'own';
  const change = (path, said) => {
    if (keys === 'own' || !path.endsWith('/dms-list')) return;
    const [of, from] = [cat, dan].map(({ id }) => said.find((one) => one.id === Number(id)));
    for (const key of ['identity_key', 'encryption_key', 'encryption_key_signature']) of[key] = from[key];
  };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96', theme: themes[0], bus: portal.address, change }, async (app, { between, mine, start }) => {
    const row = (one) => `row ${one.name ?? one}`;
    const member = (one) => `member ${one.name}`;
    const written = async (field, text) => { await app.click(field); await app.key('ctrl+a'); await app.key('BackSpace'); if (text) await app.type(text); };
    const closes = async () => { await app.key('Escape'); await app.gone('dialog'); };
    /** The dialog is still coming until then. */
    const opens = async (button, what) => { await app.click(button); await app.place(what); await rest(400); };
    await app.place('name');
    await app.click('name');
    await app.type(me.name);
    await app.click('password');
    await app.type(me.password);
    await app.key('Return');

    const seen = async (theme) => {
      const shot = async (what) => {
        await app.move([AWAY[0], AWAY[1] + 32]);
        await rest(400);
        await app.picture(join(out, `${what}-${theme}-native.png`));
      };
      await app.click(row('Climbers'));
      await app.place(member(cat));
      await app.place('message-box');
      await rest(800);
      await shot('page');
      await opens('new-group', `pick ${ben.name}`);
      await app.click(`pick ${ben.name}`);
      await shot('new');
      await closes();
      await opens('add-people', `pick ${dan.name}`);
      await shot('add');
      await closes();
      await opens('rename-group', 'group-name');
      await shot('rename');
      await closes();
      await opens('change-picture', 'upload-picture');
      await shot('picture');
      portal.answer(picture);
      await opens('upload-picture', 'crop-picture');
      for (let at = 0; at < 2; at += 1) await app.click('zoom-in');
      await shot('crop');
      await app.click('apply-crop');
      await app.gone('crop-frame');
      await app.place('remove-picture');
      await shot('cut');
      await closes();
      await opens('leave-group', 'dialog');
      await shot('leave');
      await closes();
    };
    /** Until every chat's there, they move. */
    const again = async () => { app = await start(); await app.place(row('Climbers')); await rest(700); };
    if (draws) for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      // Both at once: neither changes anything.
      await Promise.all([drawn(theme), seen(theme)]);
      for (const [what, part] of Object.entries(PARTS)) {
        const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
        execFileSync('mogrify', ['-crop', `${part.width}x${part.height}+${part.x}+${part.y + 32}`, '+repage', native]);
        console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (!does) return;

    // Made here, with two of them and a name.
    const list = async (one) => (await asked(one.page, 'GET', 'group-dms')).map(({ id }) => id);
    const before = await list(ben);
    await opens('new-group', `pick ${ben.name}`);
    await app.click(`pick ${ben.name}`);
    await rest(300);
    await app.click('confirm');
    await rest(300);
    if ((await list(ben)).length !== before.length) throw new Error('Not so: one other is not enough');
    await written('search-people', cat.name.slice(0, 4).toUpperCase());
    await app.gone(`pick ${dan.name}`);
    await app.click(`pick ${cat.name}`);
    await written('group-name', 'Swimmers');
    await app.click('confirm');
    await app.gone('dialog');
    await app.place(row('Swimmers'));
    await app.place(member(cat));
    await app.click('message-box');
    await app.type('In we go');
    await app.key('Return');
    const swimmers = await until('the group at the server', async () => (await list(ben)).find((id) => !before.includes(id)));
    await ben.page.goto(`${WEB}/dm/g/${swimmers}`);
    await ben.page.waitForSelector('.group-dm-title:has-text("Swimmers")');
    await ben.page.waitForSelector('.message-scroller :text("In we go")');
    await send(ben.page, 'After you');
    ok("a group's made and opened, and others read what's said in it");

    await opens('rename-group', 'group-name');
    await written('group-name', 'Divers');
    await app.click('confirm');
    await app.gone('dialog');
    await app.place(row('Divers'));
    await ben.page.waitForSelector('.group-dm-title:has-text("Divers")');
    await ben.page.waitForSelector('text=renamed the group to “Divers”');
    ok('another name, for everybody');

    await opens('add-people', `pick ${dan.name}`);
    if (app.has(`pick ${ben.name}`)) throw new Error("Not so: only those who aren't in it");
    await app.click(`pick ${dan.name}`);
    await rest(300);
    await app.click('confirm');
    await app.gone('dialog');
    await app.place(member(dan));
    await dan.page.goto(`${WEB}/dm/g/${swimmers}`);
    await dan.page.waitForSelector('.group-dm-title:has-text("Divers")');
    await send(ben.page, 'Welcome');
    await dan.page.waitForSelector('.message-scroller :text("Welcome")');
    if (await dan.page.$('.message-scroller :text("In we go")')) throw new Error('Not so: nothing from before');
    ok('somebody comes, and reads what is said from then on');

    // The colours at the left and right middle of the picture that ben sees, and its side.
    const theirs = () => ben.page.$eval('.group-dm-header-picture', async (img) => {
      await img.decode();
      const canvas = Object.assign(document.createElement('canvas'), { width: img.naturalWidth, height: img.naturalHeight });
      const it = canvas.getContext('2d');
      it.drawImage(img, 0, 0);
      const at = (x) => { const [r, g, b] = it.getImageData(Math.floor(x * canvas.width), canvas.height / 2, 1, 1).data; return r > 200 && b < 60 ? 'red' : b > 200 && r < 60 ? 'blue' : `${r},${g},${b}`; };
      return `${at(0.25)} ${at(0.75)} ${canvas.width} ${canvas.height}`;
    }).catch(() => null);
    await opens('change-picture', 'upload-picture');
    portal.answer(notes);
    await app.click('upload-picture');
    await app.place('trouble');
    portal.answer('');
    await app.click('upload-picture');
    await rest(300);
    portal.answer(picture);
    await opens('upload-picture', 'crop-frame');
    await app.gone('trouble');
    await app.key('Escape');
    await app.gone('crop-frame');
    await app.place('upload-picture');
    portal.answer(picture);
    await opens('upload-picture', 'crop-picture');
    await app.click('apply-crop');
    await app.gone('crop-frame');
    await app.click('confirm');
    await app.gone('dialog');
    await until('the picture, cut from the middle', async () => await theirs() === 'red blue 256 256');
    ok('a picture for it, cut from the middle; not of what is no picture; Escape only closes what is on top');

    // Dragged all the way, it's one half; and with the keyboard and the wheel.
    await opens('change-picture', 'upload-picture');
    portal.answer(picture);
    await opens('upload-picture', 'crop-picture');
    const [x, y] = await app.place('crop-frame');
    // Every other way to move and zoom it, there and back. `is`: what's true of where it was and is, and how wide.
    const moves = async (does, is) => {
      const [was, , wide] = await app.place('crop-picture');
      await does();
      await until('the picture to follow', async () => {
        const [now, , size] = await app.place('crop-picture');
        return is(now - was, size - wide);
      });
    };
    const larger = (_, by) => by > 0;
    const smaller = (_, by) => by < 0;
    await app.click('crop-frame');
    await moves(() => app.key('Right'), (by) => by < 0);
    await moves(() => app.key('Left'), (by) => by > 0);
    await moves(() => app.key('plus'), larger);
    await moves(() => app.key('minus'), smaller);
    await moves(() => app.click('zoom-in'), larger);
    await moves(() => app.click('zoom-out'), smaller);
    await moves(() => app.click('zoom'), larger);
    await moves(() => app.key('Home'), smaller);
    await app.drag([x + 250, y + 150], [x + 20, y + 150]);
    await app.wheel('crop-frame', -2);
    await app.picture(join(out, 'dragged.png'));
    await app.key('minus');
    await app.click('apply-crop');
    await app.gone('crop-frame');
    await app.click('confirm');
    await app.gone('dialog');
    await until('the half it was dragged to', async () => (await theirs())?.startsWith('blue blue'));
    ok('dragged and zoomed, that is what is cut out');

    await opens('change-picture', 'remove-picture');
    await app.click('remove-picture');
    await app.gone('remove-picture');
    await app.click('confirm');
    await app.gone('dialog');
    await ben.page.waitForSelector('.group-dm-header-picture', { state: 'detached' });
    ok('and none again');

    // What ben said last, right above the message box.
    await send(ben.page, 'Buy this');
    await rest(1000);
    const [left, top] = await app.place('message-box');
    await app.click([Math.round(left + 60), Math.round(top - 45)], 3);
    await app.click('Report Message');
    await app.click('spam');
    await app.click('share');
    await app.click('send');
    await app.click('done');
    await app.gone('dialog');
    const all = JSON.stringify(await asked(page, 'GET', 'admin/reports'));
    if (!all.includes('"Buy this"') || !all.includes(swimmers)) throw new Error(`Not so: reported, and in which group: ${all}`);
    ok('a message of a group is reported');

    await app.click(`remove ${cat.name}`);
    await app.place('dialog');
    await rest(300);
    if (!(await list(cat)).includes(swimmers)) throw new Error('Not so: it asks first');
    await app.click('confirm');
    await app.gone('dialog');
    await app.gone(member(cat));
    if ((await list(cat)).includes(swimmers)) throw new Error('Not so: cat is out of it');
    ok('somebody is taken out');

    await app.click('show-members');
    await app.gone('rename-group');
    await again();
    await app.click(row('Divers'));
    await app.place('show-members');
    await app.place('message-box');
    await rest(300);
    if (app.has('rename-group')) throw new Error('Not so: that is kept');
    await app.click('show-members');
    await app.place('rename-group');
    ok('who is in it is hidden, until it is not any more');

    await opens('leave-group', 'dialog');
    await app.click('confirm');
    await app.gone('dialog');
    await app.gone(row('Divers'));
    await app.gone('rename-group');
    if ((await list(me)).includes(swimmers)) throw new Error('Not so: we left it');
    ok('left, and it is gone from the list');

    // Another key of cat's is taken for theirs, and then they have their own again.
    keys = 'another';
    await again();
    await app.click(row(cat));
    await app.click('accept');
    await app.place('message-box');
    keys = 'own';
    await again();
    await app.click(row('Climbers'));
    await app.place('key-warning');
    await app.place('add-people');
    if (app.has('message-box')) throw new Error('Not so: nothing is sent until that is sorted out');
    await app.picture(join(out, 'changed.png'));
    await app.click('accept');
    await app.gone('key-warning');
    await app.click('message-box');
    await app.type('All here');
    await app.key('Return');
    await cat.page.goto(`${WEB}/dm/g/${climbers}`);
    await cat.page.waitForSelector('.message-scroller :text("All here")');
    ok("somebody's key has changed: nothing is sent before it is accepted");

    await asked(page, 'GET', 'group-dms');
    await between.close();
    await opens('rename-group', 'group-name');
    await app.click('confirm');
    await app.place('trouble');
    ok('without the server it says that nothing was done');
  });
} finally {
  for (const child of children.reverse()) { child.kill(); }
  await today.close();
}
