// Files that go with a message: picked, pasted, dropped, sent to somebody in today's app, and how that looks beside today's:
// node native/compare/tray.mjs <folder for the pictures> [themes]
// (after: cargo build -p voicaw-decoder --bins, then cargo build -p voicaw-app --features drive --example chat)
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, until } from './drive.mjs';
import { page as html, todaysComposer, todaysFiles } from './message.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', ...themes] = process.argv.slice(2);
if (!themes.length) themes.push('dark', 'light', 'familiar', 'halloween', 'christmas', 'slack');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-tray-'));
const at = (name) => join(folder, name);
const make = (...args) => execFileSync('convert', args, { cwd: folder });
make('-seed', '7', '-size', '3000x2000', 'plasma:tomato-steelblue', '-quality', '90', 'photo.jpg');
make('-size', '200x300', 'xc:#ffcc00', '-fill', 'black', '-draw', 'circle 100,150 100,200', 'pasted.png');
make('-size', '300x400', 'xc:#33aa55', 'pages.pdf');
execFileSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'testsrc=s=320x240:d=2', '-pix_fmt', 'yuv420p', at('film.mp4')]);
writeFileSync(at('some words that are long.txt'), 'words '.repeat(300));
writeFileSync(at('dropped.txt'), 'dropped');
writeFileSync(at('too large.bin'), Buffer.alloc(9 << 20));
const files = ['photo.jpg', 'film.mp4', 'pages.pdf', 'some words that are long.txt'];

// What opens films is looked for beside the program.
const linked = ['voicaw-decoder'].map((name) => [name, fileURLToPath(new URL(`../target/debug/examples/${name}`, import.meta.url))]).filter(([, to]) => !existsSync(to));
for (const [name, to] of linked) symlinkSync(`../${name}`, to);

const children = [];
const python = (script, args, env) => {
  const child = spawn('python3', [fileURLToPath(new URL(script, import.meta.url)), ...args], { env: { ...process.env, ...env }, stdio: ['pipe', 'pipe', 'ignore'] });
  children.push(child);
  child.said = [];
  createInterface({ input: child.stdout }).on('line', (line) => child.said.push(line));
  return child;
};
const { ann, does, line, open, close, store } = await pair(3400, ':116');
const reads = async () => (await fetch(`${store}/__reads`)).json();
const theirs = async () => (await does('read', ann)).map((one) => one.plaintext);
const browser = await launchChrome(BARS);
const [WIDTH, HEIGHT] = [620, 600];
let app;
try {
  const bus = spawn('dbus-daemon', ['--session', '--nofork', '--print-address'], { stdio: ['ignore', 'pipe', 'ignore'] });
  children.push(bus);
  const [address] = await once(createInterface({ input: bus.stdout }), 'line');
  const env = { DBUS_SESSION_BUS_ADDRESS: address, COPIED: at('pasted.png'), LARGEST: `${8 << 20}` };
  const portal = python('portal.py', [], env);
  await until('the dialog', () => portal.said.length === 1);
  let asked = 1;
  const pick = async (names) => {
    await app.click('add');
    // The first of four.
    const [x, y, width, height] = await app.place('menu');
    await app.click([x + width / 2, y + height * 0.15]);
    asked += 1;
    await until('the dialog', () => portal.said.length === asked);
    portal.stdin.write(`${names.map(at).join('\t')}\n`);
  };
  const drop = async (name, held, meanwhile = async () => {}) => {
    const from = python('dropping.py', ['20', '680', at(name)], { DISPLAY: app.display, WAYLAND_DISPLAY: '' });
    await until('what is dragged', () => from.said.includes('ready'));
    await wait(200);
    const dragging = app.drag([60, 700], [300, 200], held);
    await meanwhile();
    await dragging;
    await until('it to be dropped', () => from.said.includes('dragged'));
    from.kill();
  };

  // ---- how it looks
  const drafts = [
    { type: 'image/jpeg', name: files[0], previewUrl: `file://${at(files[0])}`, spoiler: false },
    { type: 'video/mp4', name: files[1], previewUrl: `file://${at(files[1])}` },
    { type: 'application/pdf', name: files[2], coverUrl: 'data:image/svg+xml,%3Csvg xmlns="http://www.w3.org/2000/svg" width="300" height="400"%3E%3Crect width="300" height="400" fill="%2333aa55"/%3E%3C/svg%3E' },
    { type: 'text/plain', name: files[3], size: 1800 },
    { type: 'image/png', name: 'image.png', previewUrl: `file://${at('pasted.png')}`, spoiler: true },
  ].map((draft, id) => ({ id, ...draft }));
  const [empty] = await todaysComposer([{ typed: ' ' }]);
  const { tray, over } = await todaysFiles(drafts, 'ben');
  const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT }, reducedMotion: 'reduce' });
  const both = async (theme, name, shown) => {
    const picture = (whose) => join(out, `tray-${theme}-${name}-${whose}.png`);
    await wait(300);
    await app.picture(picture('whole'));
    writeFileSync(at('page.html'), html(theme, shown).replace('</style><body>', ` #at { padding: 0 !important; height: ${HEIGHT}px !important; } .vc-column { height: 100%; display: flex; flex-direction: column; } .dm-message-wrapper { flex: 1; } </style><body>`));
    await page.goto(`file://${at('page.html')}`);
    await page.evaluate(() => document.fonts.ready);
    await wait(300);
    await page.screenshot({ path: picture('today') });
    execFileSync('convert', [picture('whole'), '-crop', `${WIDTH}x${HEIGHT}+0+32`, '+repage', picture('native')]);
    console.log(`${picture('both')}: ${sideBySide(picture('native'), picture('today'), picture('both')).toFixed(1)}% differs`);
  };
  for (const theme of themes) {
    app = await open(theme, theme, 'yes', env);
    await app.click('message-box');
    await app.click('add');
    await app.place('menu');
    await app.move([300, 200]);
    const icon = readFileSync(new URL('../assets/icons.json', import.meta.url), 'utf8');
    const [width, height, path] = JSON.parse(icon).upload;
    const [wide, high, microphone] = JSON.parse(icon).microphone;
    const second = `<button class="composer-add-item"><svg class="svg-inline--fa fa-fw" viewBox="0 0 ${wide} ${high}"><path fill="currentColor" d="${microphone}"/></svg> Voice message</button>`;
    const [across, down, poll] = JSON.parse(icon)['square-poll-horizontal'];
    const between = `<button class="composer-add-item"><svg class="svg-inline--fa fa-fw" viewBox="0 0 ${across} ${down}"><path fill="currentColor" d="${poll}"/></svg> Create poll</button>`;
    const [breadth, length, clock] = JSON.parse(icon).clock;
    const times = `<button class="composer-add-item"><svg class="svg-inline--fa fa-fw" viewBox="0 0 ${breadth} ${length}"><path fill="currentColor" d="${clock}"/></svg> Timestamps</button>`;
    const menu = `<div class="composer-add-menu"><button class="composer-add-item"><svg class="svg-inline--fa fa-fw" viewBox="0 0 ${width} ${height}"><path fill="currentColor" d="${path}"/></svg> Upload a file</button>${between}${second}${times}</div>`;
    await both(theme, 'menu', empty.replace(/(<button class="attach-button"[^>]*aria-expanded=")false(".*?<\/button>)/s, `$1true$2${menu}`));
    await app.key('Escape');
    await app.gone('menu');
    await pick(files);
    await app.place('tray');
    await app.key('F7');
    await app.key('ctrl+v');
    await until('the pasted one', () => app.has('spoiler'));
    // Films and pages are opened by programs of their own.
    await wait(2500);
    // The last one's.
    await app.click('spoiler');
    await app.move([300, 200]);
    await both(theme, 'files', empty.replace(/<form/, () => `${tray}<form`));
    await drop('dropped.txt', 1500, async () => { await app.place('drop-here'); await both(theme, 'over', empty + over); });
    await app.gone('drop-here');
    await app.close();
  }

  // ---- what happens
  app = await open('does', 'dark', '', env);
  await app.click('message-box');
  await app.type('look ');
  await pick(['photo.jpg', 'some words that are long.txt']);
  await app.place('tray');
  await drop('dropped.txt', 200);
  await wait(800);
  // The last one's again.
  await app.click('remove');
  await wait(300);
  await app.type(' at this');
  await app.picture(join(out, 'tray-removed.png'));
  line.cut();
  await app.key('Return');
  await until('it not to be sent', () => app.now()[3].length === 1);
  await app.gone('uploaded');
  check(app.now()[3][0].startsWith('look '), 'out of reach, what is sent is not, and nothing is said to be uploaded any more');
  await wait(500);
  await app.picture(join(out, 'tray-unsent.png'));
  line.isGone = false;
  await does('write', ann, 'back');
  await until('it to be back', () => app.now()[2].includes('back'));
  await app.click('retry');
  await until('it to have arrived', async () => (await theirs()).length === 2);
  const [text] = (await theirs()).filter((one) => one !== 'back');
  check(/^look !\[photo\.jpg\]\(http[^\s)]+\) !\[some words that are long\.txt\]\(http[^\s)]+\) at this$/.test(text), 'both arrive where they were put, and not what was removed');
  const [photo] = [...text.matchAll(/\((http[^)]+)\)/g)].map(([, url]) => url);
  const there = await does('file', photo);
  check(there.type === 'image/jpeg' && there.width === 3000 && there.size === readFileSync(at('photo.jpg')).length, 'the picture is what it was');
  // ben's own reading of it counts.
  await fetch(`${store}/__reads/clear`);
  await wait(1500);
  await app.picture(join(out, 'tray-sent.png'));
  check((await reads()).length === 0, 'and nothing of it is fetched again');

  await app.click('message-box');
  await pick(['too large.bin', 'dropped.txt']);
  await app.place('tray');
  await wait(500);
  await app.picture(join(out, 'tray-too-large.png'));
  // It's left and opened again.
  await app.key('F6');
  await wait(500);
  check(app.has('tray'), 'what is attached is there again when the chat is');
  // Its upload takes a while to begin.
  Object.assign(line, { slow: 1500 });
  line.cut();
  line.isGone = false;
  await app.key('Return');
  await app.place('uploaded');
  await app.picture(join(out, 'tray-uploading.png'));
  await until('it to have arrived', async () => (await theirs()).length === 3, 30000);
  await app.gone('uploaded');
  const last = (await theirs()).at(-1);
  check(last.includes('dropped.txt') && !last.includes('too large'), 'one that is too large is not attached, but the other is');
} finally {
  await app?.close();
  await browser.close();
  for (const child of children.reverse()) if (child.exitCode === null && child.signalCode === null) { child.kill(); await once(child, 'exit'); }
  await close();
  for (const [, to] of linked) rmSync(to);
  rmSync(folder, { recursive: true, force: true });
}
console.log('all good');
