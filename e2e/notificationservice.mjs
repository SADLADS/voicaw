// The real desktop app on a Linux desktop with no working notification service
// (electron/notificationService.js), under Xvfb on a D-Bus of its own, where
// org.freedesktop.Notifications can be started on demand but what's started only sleeps. Alice's
// messages come up as toasts in Bob's app, whose main process keeps answering throughout; a
// daemon starting later (a stand-in) gets the next ones; after it dies, reading the chat (which
// closes its notification) and quitting don't hang either.
//   node e2e/serve.mjs &   (the client built for the desktop app against it first: README,
//   "The real desktop app")   then   node e2e/notificationservice.mjs [screenshot dir]
// Needs dbus-daemon and, for the stand-in daemon, python3 with gi (python3-gi). Takes a minute
// (the app asks for the service again only after 30 s). E2E_NOTIFY_DISPLAY (:78) and
// E2E_NOTIFY_CDP_PORT (9378) if those are taken.
import { mkdirSync, mkdtempSync, existsSync, rmSync, writeFileSync } from 'fs';
import { spawn } from 'child_process';
import { tmpdir } from 'os';
import { dirname, join } from 'path';
import { fileURLToPath } from 'url';
import { chromium } from 'playwright-core';
import { launchChrome, signUp, makeFriends, openChat, send } from './helpers.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const shots = process.argv[2];
if (shots) mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
let failures = 0;
function check(ok, what) {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);
  if (!ok) failures++;
}
async function until(test, ms = 15000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    // (A frozen app answers nothing, DevTools included: don't wait for it past `ms`.)
    const result = Promise.resolve().then(test).catch(() => false);
    if (await Promise.race([result, sleep(end - Date.now()).then(() => false)])) return true;
    await sleep(100);
  }
  return false;
}
if (!existsSync(join(root, 'build', 'index.html'))) {
  console.log('Build the client for the desktop app first (see the top of this file).');
  process.exit(1);
}

const scratch = mkdtempSync(join(tmpdir(), 'voicaw-notify-'));
for (const dir of ['run', 'services']) mkdirSync(join(scratch, dir), { mode: 0o700 });
writeFileSync(join(scratch, 'services', 'org.freedesktop.Notifications.service'),
  '[D-BUS Service]\nName=org.freedesktop.Notifications\nExec=/bin/sleep 60\n');
writeFileSync(join(scratch, 'bus.conf'), `<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:path=${scratch}/bus</listen><servicedir>${scratch}/services</servicedir>
<policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/></policy></busconfig>`);
writeFileSync(join(scratch, 'daemon.py'), `
from gi.repository import Gio, GLib
s = lambda d, t: '<arg direction="%s" type="%s"/>' % (d, t)
X = '<node><interface name="org.freedesktop.Notifications">' \\
  '<method name="GetServerInformation">' + s('out', 's') * 4 + '</method>' \\
  '<method name="GetCapabilities">' + s('out', 'as') + '</method>' \\
  '<method name="CloseNotification">' + s('in', 'u') + '</method>' \\
  '<method name="Notify">' + ''.join(s('in', t) for t in ['s', 'u', 's', 's', 's', 'as', 'a{sv}', 'i']) + s('out', 'u') + '</method>' \\
  '</interface></node>'
def call(c, sender, path, iface, method, args, inv):
    # (Only the text: unpacking the picture too takes Python longer than D-Bus waits.)
    print(method, args.get_child_value(4).get_string() if method == 'Notify' else '', flush=True)
    inv.return_value({'GetServerInformation': GLib.Variant('(ssss)', ('stand-in', 'x', '1', '1.2')),
        'GetCapabilities': GLib.Variant('(as)', (['body', 'actions'],)), 'Notify': GLib.Variant('(u)', (7,))}.get(method))
def bus(c, name): c.register_object('/org/freedesktop/Notifications', Gio.DBusNodeInfo.new_for_xml(X).interfaces[0], call, None, None)
Gio.bus_own_name(Gio.BusType.SESSION, 'org.freedesktop.Notifications', 0, bus, lambda c, n: print('ready', flush=True), None)
GLib.MainLoop().run()
`);

const display = process.env.E2E_NOTIFY_DISPLAY || ':78';
const cdpPort = process.env.E2E_NOTIFY_CDP_PORT || '9378';
const env = {
  ...process.env, DISPLAY: display, HOME: join(scratch, 'home'), XDG_CONFIG_HOME: join(scratch, 'config'),
  XDG_RUNTIME_DIR: join(scratch, 'run'), DBUS_SESSION_BUS_ADDRESS: `unix:path=${scratch}/bus`,
};
const xvfb = spawn('Xvfb', [display, '-screen', '0', '1400x900x24'], { stdio: 'ignore' });
const dbus = spawn('dbus-daemon', [`--config-file=${join(scratch, 'bus.conf')}`, '--nofork'], { stdio: 'ignore' });
let electron = null;
let daemon = null;
const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  const bobWeb = await signUp(browser, 'bob');
  await makeFriends(alice, bobWeb);
  await openChat(alice.page, bobWeb.id);
  await bobWeb.page.context().close();

  electron = spawn(join(root, 'node_modules/electron/dist/electron'),
    [join(root, 'electron/main.js'), '--no-sandbox', `--remote-debugging-port=${cdpPort}`], { env, stdio: 'ignore' });
  const exited = new Promise((resolve) => { electron.once('exit', () => resolve(true)); });
  let app = null;
  const page = () => app.contexts().flatMap((c) => c.pages()).find((p) => p.url().startsWith('voicaw://app/'));
  await until(async () => {
    app ??= await chromium.connectOverCDP(`http://127.0.0.1:${cdpPort}`);
    return Boolean(page());
  }, 30000);
  const bob = page();
  bob.on('pageerror', (e) => console.log('[bob app] page error:', e.message));
  await bob.waitForSelector('input[placeholder="Username"]', { timeout: 30000 });
  await bob.fill('input[placeholder="Username"]', bobWeb.name);
  await bob.fill('input[placeholder="Password"]', bobWeb.password);
  await bob.press('input[placeholder="Password"]', 'Enter');
  await bob.waitForSelector('#dm-main', { timeout: 30000 });

  // How long the main process takes to answer the page, over and over (a freeze is one long answer).
  const monitor = () => bob.evaluate(() => {
    window.__slowest = 0;
    window.__asked = null;
    const ask = async () => {
      window.__asked = performance.now();
      await window.voicawDesktop.getInfo();
      window.__slowest = Math.max(window.__slowest, performance.now() - window.__asked);
      window.__asked = null;
      setTimeout(ask, 50);
    };
    ask();
  });
  await monitor();
  const slowest = () => bob.evaluate(() => {
    const ms = Math.max(window.__slowest, window.__asked === null ? 0 : performance.now() - window.__asked);
    window.__slowest = 0;
    return Math.round(ms);
  });
  const responsive = async (when) => {
    const ms = await slowest();
    check(ms < 500, `the main process keeps answering ${when} (slowest ${ms} ms)`);
  };
  const toast = (text) => bob.locator('.toast', { hasText: text });
  await slowest();

  let started = Date.now();
  await send(alice.page, 'nobody home');
  check(await until(() => toast('nobody home').count(), 10000), `no service: the message is a toast in the app (${Date.now() - started} ms)`);
  const failedAt = Date.now();
  if (failures) throw new Error('the app is frozen, or shows nothing: the rest would only wait');
  if (shots) await bob.screenshot({ path: join(shots, 'toast.png') });
  await sleep(2000);
  await responsive('while the service hangs');
  started = Date.now();
  await send(alice.page, 'still nobody');
  check(await until(() => toast('still nobody').count(), 5000), `the next is a toast at once (${Date.now() - started} ms)`);
  check(await bob.locator('.toast').count() === 1, 'one per chat');
  await toast('still nobody').locator('.toast-open').click();
  check(await until(() => bob.locator('#dm-input').count()) && /\/dm\/\d+/.test(bob.url()), `clicking it opens the chat (${bob.url()})`);
  check(await until(async () => await bob.locator('.toast').count() === 0, 2000), 'and it goes');

  // A daemon starts.
  await bob.goto('voicaw://app/settings');
  await bob.waitForTimeout(500);
  let heard = '';
  daemon = spawn('python3', [join(scratch, 'daemon.py')], { env, stdio: ['ignore', 'pipe', 'inherit'] });
  daemon.stdout.on('data', (data) => { heard += data; });
  check(await until(() => heard.includes('ready')), 'a daemon starts');
  await sleep(Math.max(0, failedAt + 31000 - Date.now()));
  await monitor(); // (the page was loaded again)
  await send(alice.page, 'anybody now');
  check(await until(() => /Notify .*anybody now/.test(heard)), 'the daemon gets the next message');
  check(await toast('anybody now').count() === 0, 'which is no longer a toast');
  await responsive('with the daemon');

  // It dies with the notification up; the chat is read.
  daemon.kill('SIGKILL');
  await sleep(300);
  await bob.evaluate((tag) => window.voicawDesktop.closeNotification(tag), `dm-${alice.id}`);
  await sleep(2000);
  await responsive('closing a notification whose daemon died');
  await send(alice.page, 'gone again');
  check(await until(() => toast('gone again').count(), 5000), 'the next message is a toast again');
  await responsive('after that');

  started = Date.now();
  electron.kill('SIGTERM');
  check(await Promise.race([exited, sleep(5000).then(() => false)]), `quits (${Date.now() - started} ms)`);
} finally {
  daemon?.kill('SIGKILL');
  electron?.kill('SIGKILL');
  await browser.close().catch(() => {});
  dbus.kill();
  xvfb.kill();
  await sleep(300);
  rmSync(scratch, { recursive: true, force: true });
}
console.log(failures ? `${failures} check(s) failed` : 'all passed');
process.exit(failures ? 1 : 0);
