// Logging in, signing up and what comes before the app, with the real program against today's server: used by mouse and
// keyboard, and photographed beside today's pages. Needs cargo build -p voicaw-app --features drive
//   node compare/front.mjs <folder for pictures> [themes, or all]
//   PARTS="signingUp twoFactor gates servers keyring look modes" for some of them
import { execFileSync, spawn } from 'node:child_process';
import { createHmac } from 'node:crypto';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { sideBySide, startNative, until, SIZE } from './drive.mjs';
import { API, WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-front-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
// All to their end, so that each closes what it started.
const all = async (parts) => { for (const { reason } of await Promise.allSettled(parts)) if (reason) throw reason; };
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

/** Between the app and the server: can be out of reach, and `change(path, answer)` can change an answer. */
async function relay(change = () => {}) {
  const { port: to, hostname: host } = new URL(API);
  const sockets = new Set();
  const asked = [];
  const server = http.createServer((request, response) => {
    asked.push(`${request.method} ${request.url}`);
    const on = http.request({ host, port: to, path: request.url, method: request.method, headers: request.headers }, (answer) => {
      const parts = [];
      answer.on('data', (part) => parts.push(part));
      answer.on('end', () => {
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
    });
    for (const [one, other] of [[on, socket], [socket, on]]) { one.on('error', () => other.destroy()); one.on('close', () => other.destroy()); }
  });
  const listen = async (port) => { server.listen(port, '127.0.0.1'); await once(server, 'listening'); };
  await listen(0);
  const { port } = server.address();
  const close = async () => { const closed = once(server, 'close'); server.close(); for (const socket of sockets) socket.destroy(); await closed; };
  return { port, asked, close, open: () => listen(port) };
}

/** A computer of somebody's: what the app keeps stays from one start to the next. */
function computer({ port, theme = 'dark', display, bus = 'unix:path=/nowhere' }) {
  const home = mkdtempSync(join(tmpdir(), 'voicaw-front-home-'));
  mkdirSync(join(home, 'voicaw'), { mode: 0o700 });
  const server = [`http://127.0.0.1:${port}/api/`, `ws://127.0.0.1:${port}/`];
  writeFileSync(join(home, 'voicaw/settings.json'), JSON.stringify({ theme, seasons_are_off: true, language: 'en-GB', server }));
  return {
    home,
    // Never this computer's own keyring.
    start: () => startNative({ display, title: ['Voicaw', 'Friends'], env: { XDG_DATA_HOME: home, DBUS_SESSION_BUS_ADDRESS: bus } }),
    done: () => rmSync(home, { recursive: true, force: true }),
  };
}

/** Uses the app on a computer of its own, and closes all of it. */
async function used(options, use) {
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

/** Scrolls until all of it is in the window, as a person would, and says where it is. */
async function seen(app, name) {
  let last = '';
  return until(`all of "${name}" to be seen`, async () => {
    const [x, y, width, height] = await app.place(name);
    const at = [x, y, width, height];
    if (y + height > SIZE.height) await app.wheel([200, 400], 3);
    else if (y < 32) await app.wheel([200, 400], -3);
    else if (String(at) === last) return at;
    last = String(at);
    await rest(120);
    return null;
  });
}
const press = async (app, name) => { await seen(app, name); await app.click(name); };
const fill = async (app, fields) => {
  for (const [name, words] of Object.entries(fields)) {
    await press(app, name);
    await app.key('ctrl+a');
    await app.type(words);
  }
};
const tick = async (app, name) => { const [x, y] = await seen(app, name); await app.click([x + 6, y + 10]); };
let count = 0;
const nameFor = (name) => `${name}${process.pid % 1000}${count += 1}`;
const PASSWORD = 'correct horse battery';
const rest = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function signsUp(app, name, more = {}) {
  await fill(app, { 'new-name': name, 'new-password': PASSWORD, ...more });
  await tick(app, 'agree');
  await press(app, 'sign-up');
}

async function keepsCode(app) {
  await app.place('code');
  await press(app, 'go-on');
  await rest(300);
  if (!app.has('code')) throw new Error('It went on without the code being kept');
  await tick(app, 'kept');
  await press(app, 'go-on');
}

/** The one-time code of an authenticator, `later` half minutes from now. */
function authenticator(secret, later = 0) {
  const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
  const bits = [...secret].map((letter) => letters.indexOf(letter).toString(2).padStart(5, '0')).join('');
  const key = Buffer.from(bits.match(/.{8}/g).map((byte) => parseInt(byte, 2)));
  const step = Buffer.alloc(8);
  step.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30000) + later));
  const mac = createHmac('sha1', key).update(step).digest();
  return String((mac.readUInt32BE(mac[19] & 15) & 0x7fffffff) % 1e6).padStart(6, '0');
}

/** As whoever's logged in to a page of today's. */
const asked = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/${path}`, { method, headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid }, body: body && JSON.stringify(body) });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json().catch(() => null);
}, [method, path, body]);

const admin = await signUp(today.browser, 'admin');

async function signingUp() {
  const name = nameFor('nadia');
  await used({ display: ':85' }, async (app, { between, start }) => {
    await app.place('log-in');
    await app.key('Return');
    await app.place('wrong');
    ok('logging in without a name says what is missing');
    await fill(app, { 'new-name': 'a b', 'new-password': PASSWORD });
    await press(app, 'sign-up');
    await rest(200);
    // The keyboard is at the box now: the space ticks it.
    await app.key('space');
    await press(app, 'sign-up');
    await rest(300);
    check(!between.asked.some((it) => it.includes('initiateregister')), 'without agreeing, or by a name that is not one, nothing is sent');
    await tick(app, 'agree');
    await signsUp(app, name);
    await keepsCode(app);
    await app.place('bird');
    ok('somebody signs up, keeps their code, and is in the app');

    app = await start();
    await app.place('bird');
    check(!app.has('log-in'), 'started again, they are still logged in');
    await app.close();
    await between.close();
    app = await start();
    await app.place('bird');
    await app.place('strip');
    ok('and without the server too, which the strip says');
    await between.open();
    await app.gone('strip');

    // Logged out by another device.
    const page = await (await today.browser.newContext()).newPage();
    await page.goto(WEB);
    await page.fill('input[placeholder="Username"]', name);
    await page.fill('input[placeholder="Password"]', PASSWORD);
    await page.click('button:has-text("Login")');
    await page.waitForSelector('#dm-main', { timeout: 20000 });
    ok("today's app opens the same account");
    await asked(page, 'DELETE', 'sessions');
    await app.place('log-in');
    ok('logged out by another device, the login page is back');
    app = await start();
    await app.place('log-in');
    ok('and nothing is kept');
    await fill(app, { name, password: 'not the password' });
    await app.key('Return');
    await app.place('wrong');
    await app.picture(join(out, 'wrong-password.png'));
    await fill(app, { password: PASSWORD });
    await app.key('Return');
    await app.place('bird');
    ok('a wrong password is refused, the right one goes in');

    // Suspended while the app is open: the login page says why.
    const { id } = await asked(page, 'GET', 'profile');
    await suspend(id);
    await app.place('wrong');
    await app.picture(join(out, 'suspended.png'));
    ok('suspended, the login page says so');
  });
}

async function suspend(id) {
  await asked(admin.page, 'POST', `admin/users/${id}/suspend`, { reason: 'Spam' });
}

async function twoFactor() {
  const user = await signUp(today.browser, 'tara');
  await user.page.goto(`${WEB}/settings/account#two-factor`);
  await user.page.click('button:has-text("Set up two-factor")');
  const secret = (await user.page.textContent('[aria-label="Key for your authenticator app"]')).replace(/\s/g, '');
  await user.page.fill('input[placeholder="Six-digit code"]', authenticator(secret));
  await user.page.fill('.two-factor-setup input[placeholder="Your password"]', user.password);
  await user.page.click('button:has-text("Turn on")');
  await user.page.waitForSelector('[aria-label="Backup codes"] li', { timeout: 20000 });
  const [first] = await user.page.$$eval('[aria-label="Backup codes"] li', (items) => items.map((item) => item.textContent));
  await used({ display: ':86' }, async (app, { start, mine }) => {
    await fill(app, { name: user.name, password: user.password });
    await app.key('Return');
    await app.place('two-factor-code');
    await press(app, 'back');
    await press(app, 'log-in');
    await app.place('two-factor-code');
    ok('back from the code to the password, and on again');
    await app.type('123456');
    await app.key('Return');
    await app.place('wrong');
    await app.picture(join(out, 'two-factor.png'));
    await app.key('ctrl+a');
    await app.type(authenticator(secret, 1));
    await app.key('Return');
    await app.place('bird');
    ok("a wrong two-factor code is refused, the authenticator's goes in");

    rmSync(join(mine.home, 'voicaw'), { recursive: true });
    mkdirSync(join(mine.home, 'voicaw'), { mode: 0o700 });
    writeFileSync(join(mine.home, 'voicaw/settings.json'), JSON.stringify({ theme: 'dark', seasons_are_off: true, language: 'en-GB', server: [`${API}/api/`, `${API.replace('http', 'ws')}/`] }));
    app = await start();
    await press(app, 'forgot');
    await press(app, 'back');
    await press(app, 'forgot');
    await fill(app, { name: user.name, 'recovery-code': user.recoveryCode.toLowerCase(), 'new-password': 'another password', again: 'another one' });
    await press(app, 'recover');
    await app.place('wrong');
    ok('new passwords that differ are refused');
    await fill(app, { again: 'another password' });
    await app.key('Return');
    await app.place('code');
    await app.picture(join(out, 'new-code.png'));
    await press(app, 'copy');
    await keepsCode(app);
    await app.place('two-factor-code');
    await app.type(first);
    await app.key('Return');
    await app.place('bird');
    ok('a forgotten password: the recovery code, a new one kept, a backup code, and in');
  });
}

async function gates() {
  const user = await signUp(today.browser, 'theo');
  let accepted = false;
  let stores = false;
  let tried = 3;
  const change = (path, said) => {
    if (path === '/api/terms/accept') accepted = true;
    if ('twoFactorFailures' in said) said.twoFactorFailures = tried;
    if (path === '/api/two-factor/failures/seen') tried = 0;
    if ('termsAccepted' in said) said.termsAccepted = accepted;
    if ('hasRecoveryCode' in said) said.hasRecoveryCode = stores;
  };
  await used({ display: ':87', change }, async (app, { between, start }) => {
    await fill(app, { name: user.name, password: user.password });
    await app.key('Return');
    await app.place('code');
    ok('an account without a recovery code gets one');
    await between.close();
    await tick(app, 'kept');
    await press(app, 'go-on');
    await app.place('skip');
    await app.picture(join(out, 'not-stored.png'));
    ok('one that cannot be stored says so');
    await press(app, 'skip');
    await app.place('terms-gate');
    ok('and can be skipped');
    await between.open();
    await press(app, 'log-out');
    await fill(app, { name: user.name, password: user.password });
    await app.key('Return');
    await tick(app, 'kept');
    stores = true;
    await press(app, 'go-on');
    await app.place('terms-gate');
    check(between.asked.includes('PUT /api/recovery-code'), 'and is stored once it can be');
    await app.picture(join(out, 'terms.png'));
    await press(app, 'go-on');
    await rest(300);
    check(!accepted, 'the terms need the tick');
    app = await start();
    await tick(app, 'agree');
    await press(app, 'go-on');
    await app.place('bird');
    ok('accepted, the app opens');
    await app.place('wrong-codes');
    await app.move([600, 600]);
    await rest(400);
    await app.picture(join(out, 'wrong-codes.png'));
    await press(app, 'dismiss-codes');
    await app.gone('wrong-codes');
    await until('the server to be told', () => between.asked.includes('POST /api/two-factor/failures/seen'));
    ok('wrong two-factor codes are told of until dismissed, which the server is told');
    // As one from before there were recovery codes.
    [stores, tried] = [false, 1];
    app = await start();
    await app.place('no-code');
    await app.place('change-password');
    await app.move([600, 600]);
    await rest(400);
    await app.picture(join(out, 'no-code.png'));
    await press(app, 'change-password');
    await app.gone('no-code');
    check(!app.has('wrong-codes'), 'changing the password goes to Settings, and the notice goes');
    app = await start();
    await press(app, 'dismiss-code');
    await app.gone('no-code');
    app = await start();
    await app.place('bird');
    await rest(500);
    check(!app.has('no-code'), 'no recovery code is said until dismissed, for good');
    accepted = false;
    app = await start();
    await press(app, 'log-out');
    await app.place('log-in');
    await until('the server to be told', () => between.asked.includes('POST /api/logout'));
    ok('or they log out, which the server is told');
  });
}

async function servers() {
  await used({ display: ':88' }, async (app, { mine }) => {
    await press(app, 'change-server');
    await press(app, 'cancel');
    await press(app, 'change-server');
    await app.type('not a server');
    await app.key('Return');
    await app.place('wrong');
    await app.key('ctrl+a');
    await app.type('http://example.com');
    await app.key('Return');
    await rest(500);
    await app.picture(join(out, 'server.png'));
    ok('an address that is none, or not encrypted, is refused');
    await app.key('ctrl+a');
    await app.type(API);
    await app.key('Return');
    await app.gone('address');
    await app.place('change-server');
    const kept = () => execFileSync('cat', [join(mine.home, 'voicaw/settings.json')]).toString();
    await until('it to be kept', () => kept().includes(new URL(API).port));
    ok('another server is chosen, and kept');
    const user = await signUp(today.browser, 'sera');
    await fill(app, { name: user.name, password: user.password });
    await app.key('Return');
    await app.place('bird');
    ok('and logged in to');
  });
}

/** A D-Bus and GNOME's keyring for this alone. */
async function desktop() {
  const folder = mkdtempSync(join(tmpdir(), 'voicaw-front-bus-'));
  writeFileSync(join(folder, 'bus.conf'), `<busconfig><type>session</type><listen>unix:dir=${folder}</listen><policy context='default'><allow send_destination='*' eavesdrop='true'/><allow eavesdrop='true'/><allow own='*'/></policy></busconfig>`);
  const bus = spawn('dbus-daemon', [`--config-file=${join(folder, 'bus.conf')}`, '--nofork', '--print-address'], { stdio: ['ignore', 'pipe', 'ignore'] });
  const [address] = await once(createInterface({ input: bus.stdout }), 'line');
  let keyring;
  const env = { ...process.env, DBUS_SESSION_BUS_ADDRESS: address, XDG_DATA_HOME: join(folder, 'keyrings'), XDG_RUNTIME_DIR: folder };
  const stop = async (child) => { if (child && child.exitCode === null && child.signalCode === null) { child.kill(); await once(child, 'exit'); } };
  return {
    address,
    async open() {
      keyring = spawn('gnome-keyring-daemon', ['--foreground', '--unlock', '--components=secrets'], { env, stdio: ['pipe', 'ignore', 'ignore'] });
      keyring.stdin.end('password');
      await until('the keyring', () => {
        try {
          return execFileSync('dbus-send', [`--bus=${address}`, '--print-reply', '--dest=org.freedesktop.secrets', '/org/freedesktop/secrets/aliases/default', 'org.freedesktop.DBus.Properties.Get', 'string:org.freedesktop.Secret.Collection', 'string:Locked'], { stdio: ['ignore', 'pipe', 'ignore'] }).includes('false');
        } catch { return false; }
      });
    },
    lock: () => stop(keyring),
    async close() { await stop(keyring); await stop(bus); rmSync(folder, { recursive: true, force: true }); },
  };
}

async function keyring() {
  const user = await signUp(today.browser, 'kim');
  const theirs = await desktop();
  try {
    await theirs.open();
    await used({ display: ':89', bus: theirs.address }, async (app, { start, mine }) => {
      await fill(app, { name: user.name, password: user.password });
      await app.key('Return');
      await app.place('bird');
      check(execFileSync('head', ['-c', '10', join(mine.home, 'voicaw/key')]).toString() === 'v1.system.', 'the keyring has the key');
      await app.close();
      await theirs.lock();
      app = await start();
      await app.place('locked');
      await app.picture(join(out, 'locked.png'));
      await press(app, 'try-again');
      await rest(500);
      check(app.has('locked') && !app.has('log-in'), 'without the keyring it says so, and forgets nothing');
      await theirs.open();
      await until('it to be theirs again', async () => { if (app.has('locked')) await press(app, 'try-again'); await rest(300); return app.has('bird'); });
      ok('once it opens, they are logged in');
      await app.close();
      await theirs.lock();
      app = await start();
      await press(app, 'afresh');
      await app.place('log-in');
      ok('or they log in afresh');
    });
  } finally {
    await theirs.close();
  }
}

/** Changes how people sign up, for everybody: after the others. */
async function modes() {
  const set = (key, value) => asked(admin.page, 'PUT', `admin/settings/${key}`, { value });
  await set('signupMode', 'request');
  await set('signupReason', 'required');
  await used({ display: ':85' }, async (app, { between, start }) => {
    await app.place('reason');
    const page = await today.open('dark');
    await page.goto(WEB);
    await page.waitForSelector('textarea[name="reason"]');
    await page.screenshot({ path: join(out, 'request-today.png') });
    await app.move([5, 60]);
    await app.picture(join(out, 'request-native.png'));
    const name = nameFor('petra');
    await signsUp(app, name);
    await app.place('wrong');
    check(!between.asked.some((it) => it.includes('initiateregister')), 'a reason is asked for');
    await fill(app, { reason: 'I climb' });
    await press(app, 'sign-up');
    await keepsCode(app);
    await app.place('pending');
    await app.picture(join(out, 'pending.png'));
    ok('somebody who has to be let in waits');
    app = await start();
    await app.place('pending');
    const { requests } = await asked(admin.page, 'GET', 'admin');
    const theirs = requests.find((it) => it.username === name);
    check(theirs.reason === 'I climb', 'the admin sees why');
    await asked(admin.page, 'POST', `admin/requests/${theirs.id}/approve`, {});
    await app.place('bird');
    ok('let in, the app opens by itself');
  });
  await used({ display: ':85' }, async (app) => {
    const name = nameFor('quinn');
    await signsUp(app, name, { reason: 'I climb too' });
    await keepsCode(app);
    await press(app, 'withdraw');
    await press(app, 'cancel');
    await press(app, 'withdraw');
    await app.type('not the password');
    await app.key('Return');
    await app.place('wrong');
    await app.picture(join(out, 'withdraw.png'));
    await app.key('ctrl+a');
    await app.type(PASSWORD);
    await press(app, 'withdraw-now');
    await app.place('log-in');
    const { requests } = await asked(admin.page, 'GET', 'admin');
    check(!requests.some((it) => it.username === name), 'or they withdraw, and the account is gone');
  });
  await set('signupMode', 'invite');
  await used({ display: ':85' }, async (app) => {
    const name = nameFor('rosa');
    await signsUp(app, name);
    await app.place('wrong');
    await fill(app, { invite: 'nonsense' });
    await press(app, 'sign-up');
    await rest(1000);
    await app.place('wrong');
    await app.picture(join(out, 'invite.png'));
    const { invite: { code } } = await asked(admin.page, 'POST', 'admin/invites', {});
    await fill(app, { invite: `${WEB}/join/${code}` });
    await press(app, 'sign-up');
    await keepsCode(app);
    await app.place('bird');
    ok("with an admin's invite somebody is in at once");
  });
}

/** Beside today's, in each theme. */
async function look() {
  const one = async (theme, at) => {
    const picture = (what, whose) => join(out, `${what}-${theme}-${whose}.png`);
    const shots = ['first', 'forgotten'];
    // Under a title bar as the app's.
    const page = await today.open(theme, { width: SIZE.width, height: SIZE.height - 32 });
    await page.goto(WEB);
    await page.waitForSelector('.login-server');
    await page.addStyleTag({ content: '* { caret-color: transparent !important; }' });
    await page.evaluate(() => document.fonts.ready);
    const shoot = async (what) => {
      await page.screenshot({ path: `${picture(what, 'today')}.png` });
      execFileSync('convert', [`${picture(what, 'today')}.png`, '-gravity', 'south', '-background', 'gray', '-extent', `${SIZE.width}x${SIZE.height}`, picture(what, 'today')]);
      rmSync(`${picture(what, 'today')}.png`);
    };
    await shoot('first');
    await page.click('text=Forgot password?');
    await page.mouse.move(5, 5);
    await shoot('forgotten');
    await page.close();
    await used({ display: `:${90 + at}`, theme }, async (app) => {
      await app.place('log-in');
      await app.move([5, 60]);
      await rest(300);
      await app.picture(picture('first', 'native'));
      await press(app, 'forgot');
      await app.place('recover');
      await app.move([5, 60]);
      await rest(300);
      await app.picture(picture('forgotten', 'native'));
    });
    for (const what of shots) {
      const both = picture(what, 'both');
      console.log(`${both}: ${sideBySide(picture(what, 'native'), picture(what, 'today'), both).toFixed(1)}% differs`);
    }
  };
  for (let from = 0; from < themes.length; from += 3) await all(themes.slice(from, from + 3).map(one));
}

const parts = { signingUp, twoFactor, gates, servers, keyring, look, modes };
const wanted = process.env.PARTS?.split(' ') ?? Object.keys(parts);
try {
  await all(wanted.filter((part) => part !== 'modes').map((part) => parts[part]()));
  if (wanted.includes('modes')) await parts.modes();
  console.log('all good');
} finally {
  await today.close();
}
