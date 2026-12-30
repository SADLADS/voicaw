// Two that write to each other on a throwaway server: ann in the native app, ben in today's. The server can be out of
// reach of ann's, or slow.
import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import net from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { startNative, until } from './drive.mjs';

const root = join(import.meta.dirname, '../..');
const PASSWORD = 'correct horse';

export const wait = (ms) => new Promise((done) => { setTimeout(done, ms); });
export const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); console.log(`  ok   ${what}`); };

/** `port` and the two after it are used, and the screen `display`. */
export async function pair(port, display) {
  const [api, near] = [`http://127.0.0.1:${port}`, `http://127.0.0.1:${port + 2}`];
  const env = { ...process.env, NODE_NO_WARNINGS: '1' };
  const sockets = new Set();
  // `asked`: what ann's app changed on the server, as `POST /api/...`.
  const line = { isGone: false, slow: 0, asked: [], cut() { line.isGone = true; for (const one of sockets) one.destroy(); } };
  const between = net.createServer((socket) => {
    if (line.isGone) { socket.destroy(); return; }
    const on = net.connect(port, '127.0.0.1');
    for (const one of [socket, on]) { sockets.add(one); one.on('error', () => {}); one.on('close', () => { sockets.delete(one); socket.destroy(); on.destroy(); }); }
    on.pipe(socket);
    // Heard only once it's passed on: what comes before would be lost.
    setTimeout(() => {
      socket.pipe(on);
      socket.on('data', (sent) => { line.asked.push(...(sent.toString('latin1').match(/^(?:POST|PUT|DELETE) \S+(?= HTTP)/gm) ?? [])); });
    }, line.slow);
  }).listen(port + 2, '127.0.0.1');
  const folder = mkdtempSync(join(tmpdir(), 'voicaw-chat-'));
  const server = spawn('node', ['e2e/start-api.mjs'], { cwd: root, env: { ...env, E2E_API_PORT: `${port}`, E2E_S3_PORT: `${port + 1}` }, stdio: 'ignore' });
  const todays = [];
  const close = async () => {
    for (const one of todays) one.kill();
    server.kill();
    line.cut();
    between.close();
    rmSync(folder, { recursive: true, force: true });
  };
  try {
    const config = await until('the server', async () => { try { return await (await fetch(`${api}/api/config`)).json(); } catch { return null; } });
    const helper = (name) => join(root, 'native/client/src/throwaway', name);
    for (const username of ['ann', 'ben']) {
      execFileSync('node', [helper('today.mjs'), api, 'register', JSON.stringify({ username, password: PASSWORD, terms: config.termsVersion })], { env, stdio: 'ignore' });
    }
    const { id: ann } = JSON.parse(execFileSync('node', [helper('today.mjs'), api, 'login', JSON.stringify({ username: 'ann', password: PASSWORD })], { env }).toString().trim().split('\n').pop());
    // Somebody in today's app: what they do there, and who they are.
    const today = async (username) => {
      const one = spawn('node', [helper('chats.mjs'), api, username, PASSWORD], { env, stdio: ['pipe', 'pipe', 'inherit'] });
      todays.push(one);
      const answers = [];
      createInterface({ input: one.stdout }).on('line', (said) => { if (said.startsWith('\u0001')) answers.shift()(JSON.parse(said.slice(1))); });
      const answer = () => new Promise((done, failed) => { answers.push(({ ok, error }) => (error ? failed(new Error(error)) : done(ok))); });
      const id = await answer();
      return { id, does: (...what) => { one.stdin.write(`${JSON.stringify(what)}\n`); return answer(); } };
    };
    const { id, does } = await today('ben');
    // `kept`: which of ann's devices it is. `more`: what else it finds in its environment.
    const open = async (kept, theme = 'dark', isStill = '', more = {}, size = { width: 620, height: 632 }) => {
      const app = await startNative({ program: 'examples/chat', args: [api, near, 'ann', PASSWORD, `${id}`, join(folder, kept)], size, env: { THEME: theme, STILL: isStill, STORE: `http://localhost:${port + 1}`, ...more }, display });
      // Every state it was in: [only kept, whether there's more, texts, those that couldn't be sent].
      app.states = () => app.log().split('\n').filter((said) => said.startsWith('shown ')).map((said) => JSON.parse(said.slice(6)));
      app.now = () => app.states().at(-1) ?? [false, false, [], []];
      app.shows = (what, is) => until(what, () => is(app.now()) || null)
        .catch(() => { throw new Error(`Not so: ${what}. ${JSON.stringify(app.now()).slice(-400)}`); })
        .then(() => console.log(`  ok   ${what}`));
      return app;
    };
    return { ann, does, today, line, open, close, store: `http://localhost:${port + 1}` };
  } catch (error) {
    await close();
    throw error;
  }
}
