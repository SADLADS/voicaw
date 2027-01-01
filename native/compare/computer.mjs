// A computer with the real program on it, and what's between it and a throwaway server (today.mjs), which can be out of reach.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { once } from 'node:events';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { startNative } from './drive.mjs';
import { API } from './today.mjs';

/** What a client says over its websocket, given to `heard` as it's said: from what it sends after its request. */
function listens(heard) {
  let rest = Buffer.alloc(0);
  return (data) => {
    rest = Buffer.concat([rest, data]);
    for (;;) {
      if (rest.length < 2) return;
      const short = rest[1] & 127;
      const after = { 126: 4, 127: 10 }[short] ?? 2;
      if (rest.length < after + 4) return;
      const length = { 126: () => rest.readUInt16BE(2), 127: () => Number(rest.readBigUInt64BE(2)) }[short]?.() ?? short;
      const end = after + 4 + length;
      if (rest.length < end) return;
      const mask = rest.subarray(after, after + 4);
      const said = Buffer.from(rest.subarray(after + 4, end)).map((byte, at) => byte ^ mask[at % 4]);
      if ((rest[0] & 15) === 1) heard(JSON.parse(said));
      rest = rest.subarray(end);
    }
  };
}

/** Between the app and the server: can be out of reach, can take `slows(ms)` for an answer, and `change(path, answer)` can change an answer. */
async function relay(change = () => {}) {
  const { port: to, hostname: host } = new URL(API);
  const sockets = new Set();
  const asked = [];
  /** What it last said of where somebody is, and when. */
  const told = {};
  let slow = 0;
  const server = http.createServer((request, response) => {
    asked.push(`${request.method} ${request.url}`);
    const on = http.request({ host, port: to, path: request.url, method: request.method, headers: request.headers }, (answer) => {
      const parts = [];
      answer.on('data', (part) => parts.push(part));
      answer.on('end', async () => {
        await new Promise((done) => { setTimeout(done, slow); });
        let body = Buffer.concat(parts);
        const headers = { ...answer.headers };
        if (headers['content-type']?.includes('json')) {
          const said = JSON.parse(body);
          change(request.url, said);
          body = Buffer.from(JSON.stringify(said));
        }
        delete headers['transfer-encoding'];
        delete headers['content-encoding'];
        response.writeHead(answer.statusCode, { ...headers, 'content-length': body.length }).end(body);
      });
    });
    on.on('error', () => response.destroy());
    delete request.headers['accept-encoding'];
    on.removeHeader('accept-encoding');
    request.pipe(on);
  });
  server.on('connection', (socket) => { sockets.add(socket); socket.on('close', () => sockets.delete(socket)); });
  server.on('upgrade', (request, socket, head) => {
    const on = net.connect(Number(to), host, () => {
      const lines = [];
      for (let at = 0; at < request.rawHeaders.length; at += 2) lines.push(`${request.rawHeaders[at]}: ${request.rawHeaders[at + 1]}`);
      on.write(`GET ${request.url} HTTP/1.1\r\n${lines.join('\r\n')}\r\n\r\n`);
      on.write(head);
      on.pipe(socket).pipe(on);
      socket.on('data', listens((said) => { if (said.type === 'presence') Object.assign(told, { presence: said, at: Date.now() }); }));
    });
    for (const [one, other] of [[on, socket], [socket, on]]) { one.on('error', () => other.destroy()); one.on('close', () => other.destroy()); }
  });
  const listen = async (port) => { server.listen(port, '127.0.0.1'); await once(server, 'listening'); };
  await listen(0);
  const { port } = server.address();
  const close = async () => { const closed = once(server, 'close'); server.close(); for (const socket of sockets) socket.destroy(); await closed; };
  return { port, asked, told, close, open: () => listen(port), slows: (ms) => { slow = ms; } };
}

/** A computer of somebody's: what the app keeps stays from one start to the next. `always`: settings besides the theme. */
function computer({ port, theme = 'dark', always = {}, display, bus = 'unix:path=/nowhere', env = {} }) {
  const home = mkdtempSync(join(tmpdir(), 'voicaw-front-home-'));
  mkdirSync(join(home, 'voicaw'), { mode: 0o700 });
  const server = [`http://127.0.0.1:${port}/api/`, `ws://127.0.0.1:${port}/`];
  const wear = (theme, others = {}) => writeFileSync(join(home, 'voicaw/settings.json'), JSON.stringify({ theme, seasons_are_off: true, language: 'en-GB', server, ...always, ...others }));
  wear(theme);
  return {
    home,
    // From the next start on.
    wear,
    // Never this computer's own keyring.
    start: () => startNative({ display, title: ['Voicaw', 'Friends'], env: { XDG_DATA_HOME: home, DBUS_SESSION_BUS_ADDRESS: bus, ...env } }),
    done: () => rmSync(home, { recursive: true, force: true }),
  };
}

/** The dialog that asks which file, or where to, on a bus that only this has. */
export async function desktop() {
  const bus = spawn('dbus-daemon', ['--session', '--nofork', '--print-address'], { stdio: ['ignore', 'pipe', 'ignore'] });
  const [address] = await once(createInterface({ input: bus.stdout }), 'line');
  const portal = spawn('python3', [fileURLToPath(new URL('portal.py', import.meta.url))], { env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: address }, stdio: ['pipe', 'pipe', 'inherit'] });
  const lines = createInterface({ input: portal.stdout });
  await once(lines, 'line');
  /** What it was asked. */
  const said = [];
  lines.on('line', (line) => said.push(line));
  return {
    address,
    said,
    answer: (path) => portal.stdin.write(`${path}\n`),
    close: async () => { for (const child of [portal, bus]) { const ended = once(child, 'exit'); child.kill(); await ended; } },
  };
}

/** Uses the app on a computer of its own, and closes all of it. `out`: where a picture goes if something's wrong. */
export async function used(out, options, use) {
  const between = await relay(options.change);
  const mine = computer({ port: between.port, ...options });
  let app;
  const start = async () => { await app?.close(); app = null; app = await mine.start(); return app; };
  try {
    await use(await start(), { between, mine, start });
  } catch (error) {
    try { await app?.picture(join(out, `failed-${options.display.slice(1)}.png`)); } catch { /* It's gone. */ }
    throw error;
  } finally {
    await app?.close();
    await between.close().catch(() => {});
    mine.done();
  }
}
