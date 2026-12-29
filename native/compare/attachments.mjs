// Files in messages, in the native window, from a store on this computer and encrypted by today's app: that they're
// shown, saved and uncovered: node native/compare/attachments.mjs <folder for the pictures>
// (after: cargo build --features drive --example messages)
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { encryptChunkedAttachment } from '../../client/src/services/chunkedAttachment.js';
import { startNative, until } from './drive.mjs';

const [out = '.'] = process.argv.slice(2);
const size = { width: 620, height: 760 };
const folder = mkdtempSync(join(tmpdir(), 'voicaw-attachments-'));
const ok = (what) => console.log(`  ok   ${what}`);
const make = (colour, width, height) => execFileSync('convert', ['-size', `${width}x${height}`, `xc:${colour}`, 'png:-']);

// The store: what's asked of it, and one that's held back until it's let go.
const files = new Map();
const asked = [];
let letGo;
const mayGo = new Promise((done) => { letGo = done; });
const store = createServer(async ({ url, headers }, answer) => {
  asked.push({ url, headers });
  const file = files.get(url);
  if (!file) return answer.writeHead(404).end();
  answer.writeHead(200, { 'Content-Length': file.length });
  if (!url.includes('large')) return answer.end(file);
  answer.write(file.subarray(0, file.length / 2));
  await mayGo;
  return answer.end(file.subarray(file.length / 2));
}).listen(0, '127.0.0.1');
await once(store, 'listening');
const at = `http://127.0.0.1:${store.address().port}`;

async function add(name, file, about, small) {
  const { data, key, nonce, poster } = await encrypted(file, small);
  files.set(`/uploads/${name}.bin`, data);
  if (poster) files.set(`/uploads/${name}-small.bin`, poster);
  const parts = new URLSearchParams({ v: 2, k: key, n: nonce, s: file.length, ...about, ...(poster && { p: `${name}-small.bin` }) });
  return `${at}/uploads/${name}.bin#${parts}`;
}
async function encrypted(file, small) {
  const { blob, poster, ...rest } = await encryptChunkedAttachment(new Blob([file]), small && new Blob([small]));
  const bytes = async (it) => it && Buffer.from(await it.arrayBuffer());
  return { ...rest, data: await bytes(blob), poster: await bytes(poster) };
}

const large = Buffer.alloc(700_000, 'a file ');
const shown = await add('shown', make('#ff00ff', 200, 100), { t: 'image/png', w: 200, h: 100 });
const hidden = await add('hidden', make('#00ff00', 200, 100), { t: 'image/png', w: 200, h: 100, sp: 1 });
const small = await add('smaller', make('#ff0000', 400, 200), { t: 'image/png', w: 400, h: 200 }, make('#0000ff', 200, 100));
const book = await add('book', Buffer.from('a book'), { t: 'application/epub+zip', w: 200, h: 300 }, make('#ffff00', 100, 150));
const file = await add('large', large, { t: 'text/plain' });
const gone = await add('gone', make('#00ffff', 200, 100), { t: 'image/png', w: 200, h: 100 });
files.delete('/uploads/gone.bin');
const texts = [`![shown.png](${shown})`, `![hidden.png](${hidden})`, `![smaller.png](${small})`, `![a book.epub](${book})`, `![../a: file.txt](${file})`, `![gone.png](${gone})`];
const list = join(folder, 'messages.json');
writeFileSync(list, JSON.stringify(texts.map((text, n) => ({ by: 7, name: 'ann', at: 1766563200 + n, text }))));

// The dialog that asks where to, on a bus that only this has.
const children = [];
const bus = spawn('dbus-daemon', ['--session', '--nofork', '--print-address'], { stdio: ['ignore', 'pipe', 'ignore'] });
children.push(bus);
let app;
try {
  const [address] = await once(createInterface({ input: bus.stdout }), 'line');
  const portal = spawn('python3', [fileURLToPath(new URL('portal.py', import.meta.url))], { env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: address }, stdio: ['pipe', 'pipe', 'inherit'] });
  children.push(portal);
  const suggested = [];
  createInterface({ input: portal.stdout }).on('line', (line) => suggested.push(line));
  await until('the dialog', () => suggested.length === 1);

  const display = ':108';
  app = await startNative({ program: 'examples/messages', args: ['dark'], env: { MESSAGES: list, STORE: at, DBUS_SESSION_BUS_ADDRESS: address }, size, display });
  const env = { ...process.env, DISPLAY: display };
  // How much of the window is in a colour, and where that is.
  const count = (colour) => Number(execFileSync('sh', ['-c', `import -window root -crop ${size.width}x${size.height}+0+0 +repage -depth 8 ppm:- | convert - -fuzz 6% -fill black +opaque '${colour}' -fill white -opaque '${colour}' -format '%[fx:round(mean*w*h)]' info:`], { env }));
  const place = (colour) => {
    const [, width, height, x, y] = execFileSync('sh', ['-c', `import -window root -crop ${size.width}x${size.height}+0+0 +repage -depth 8 ppm:- | convert - -fuzz 6% -fill black +opaque '${colour}' -trim -format '%wx%h%O' info:`], { env }).toString().match(/(\d+)x(\d+)\+(\d+)\+(\d+)/).map(Number);
    return { x, y, width, height };
  };
  await until('a picture', () => count('#ff00ff') > 19_000);
  ok('a picture is opened, as large as it is');
  await until('its smaller one', () => count('#0000ff') > 70_000);
  if (count('#ff0000') || asked.some(({ url }) => url === '/uploads/smaller.bin')) throw new Error('The whole of one was fetched');
  ok('only the smaller one of a large one is fetched');
  await until('the front of a book', () => count('#ffff00') > 7000);
  ok('a book has its front');
  if (count('#00ff00')) throw new Error('A spoiler is seen');
  if (asked.some(({ headers }) => headers.referer || headers.cookie)) throw new Error('It says more than it should');
  await app.picture(join(out, 'attachments.png'));

  const pink = place('#ff00ff');
  await app.click([pink.x + 20, pink.y + 20]);
  await until('the picture to be opened', () => app.log().includes('pressed Picture('));
  ok('a picture opens');
  // Right under it.
  await app.click([pink.x + 20, pink.y + pink.height + 60]);
  await until('what was under the cover', () => count('#00ff00') > 19_000);
  ok('a spoiler is shown once it is pressed');
  const front = place('#ffff00');
  await app.click([front.x + 110, front.y + 65]);
  await until('the book to be opened', () => app.log().includes('pressed Document('));
  if (/Document\([^)]*k=/.test(app.log())) throw new Error('Its key is told');
  ok('a book opens');

  // Its button is found by its colour (`--vc-accent`), under the book.
  const under = front.y + front.height + 10;
  const seen = execFileSync('sh', ['-c', `import -window root -crop ${size.width}x64+0+${under} +repage -depth 8 ppm:- | convert - -fuzz 2% -fill black +opaque '#6a52c9' -trim -format '%wx%h%O' info:`], { env }).toString();
  const [, width, height, x, y] = seen.match(/(\d+)x(\d+)\+(\d+)\+(\d+)/).map(Number);
  const save = () => app.click([x + width / 2, under + y + height / 2]);
  await save();
  await until('where to', () => suggested.length === 2);
  if (suggested[1] !== 'a_ file.txt') throw new Error(`It suggests ${suggested[1]}`);
  portal.stdin.write('\n');
  await new Promise((done) => { setTimeout(done, 300); });
  if (asked.some(({ url }) => url.includes('large'))) throw new Error('It is fetched though nobody said where to');
  ok('nothing is saved unless somebody says where to');
  const to = join(folder, 'saved.txt');
  await save();
  await until('where to', () => suggested.length === 3);
  portal.stdin.write(`${to}\n`);
  await until('half of it', () => existsSync(`${to}.part`));
  await new Promise((done) => { setTimeout(done, 300); });
  await app.picture(join(out, 'attachments-saving.png'));
  if (existsSync(to)) throw new Error('It is there before it is whole');
  letGo();
  await until('all of it', () => existsSync(to));
  if (!readFileSync(to).equals(large)) throw new Error('It is not what it was');
  if (readdirSync(folder).some((name) => name.endsWith('.part'))) throw new Error('Something is left');
  ok('a file is saved as it was');
  await app.picture(join(out, 'attachments-saved.png'));
} finally {
  await app?.close();
  for (const child of children.reverse()) if (child.exitCode === null) { child.kill(); await once(child, 'exit'); }
  store.close();
  rmSync(folder, { recursive: true });
}
process.exit(0);
