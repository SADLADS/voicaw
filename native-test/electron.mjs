// Today's desktop app measured as the native test measures itself: the same 300 messages, wheel
// and window size. Needs what e2e/desktopmemory.mjs needs.   OUT=<dir> node native-test/electron.mjs
import { mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'fs';
import { spawn, execFileSync } from 'child_process';
import { tmpdir } from 'os';
import { join, dirname } from 'path';
import { fileURLToPath } from 'url';
import { chromium } from 'playwright-core';
import { launchChrome, signUp, makeFriends, openChat } from '../e2e/helpers.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const display = process.env.E2E_MEMORY_DISPLAY || ':74';
const cdpPort = process.env.E2E_MEMORY_CDP_PORT || '9374';
const electronBin = join(root, 'node_modules/electron/dist/electron');
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// Every process under `rootPid`, with its Chromium type and PSS in MB.
function processes(rootPid) {
  const children = new Map();
  for (const pid of readdirSync('/proc').filter((d) => /^\d+$/.test(d))) {
    try {
      const ppid = readFileSync(`/proc/${pid}/stat`, 'utf8').split(') ')[1].split(' ')[1];
      if (!children.has(ppid)) children.set(ppid, []);
      children.get(ppid).push(pid);
    } catch { /* gone */ }
  }
  const tree = [];
  const walk = (pid) => { tree.push(pid); for (const child of children.get(pid) ?? []) walk(child); };
  walk(String(rootPid));
  const found = [];
  for (const pid of tree) {
    try {
      // Chromium rewrites its command line, joining the arguments with spaces.
      const args = readFileSync(`/proc/${pid}/cmdline`, 'utf8').split(/[\0 ]/);
      const flag = (name) => args.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3);
      const sub = flag('utility-sub-type');
      const type = `${flag('type') ?? 'main (Node)'}${sub ? `: ${sub.split('.').pop()}` : ''}`;
      const mb = Number(/^Pss:\s+(\d+)/m.exec(readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8'))[1]) / 1024;
      found.push({ pid, type, mb });
    } catch { /* gone */ }
  }
  return found;
}

function report(label, list, heapMb) {
  const byType = {};
  for (const { type, mb } of list) {
    byType[type] ??= { count: 0, mb: 0 };
    byType[type].count++;
    byType[type].mb += mb;
  }
  const total = list.reduce((sum, p) => sum + p.mb, 0);
  console.log(`\n== ${label}: ${total.toFixed(0)} MB${heapMb != null ? ` (page JS heap ${heapMb.toFixed(0)} MB)` : ''}`);
  for (const [type, { count, mb }] of Object.entries(byType).sort((a, b) => b[1].mb - a[1].mb)) {
    console.log(`  ${mb.toFixed(0).padStart(5)} MB  ${type}${count > 1 ? ` ×${count}` : ''}`);
  }
}

// Logs each helper process the moment it appears (with what the page was doing), until stopped.
function watchSpawns(rootPid, t0, page) {
  const seen = new Set();
  const timer = setInterval(() => {
    for (const { pid, type } of processes(rootPid)) {
      if (seen.has(pid)) continue;
      seen.add(pid);
      if (seen.size > 1) console.log(`  + ${type} at ${Date.now() - t0} ms${page() ? ` (${page().url()})` : ''}`);
    }
  }, 50);
  return () => clearInterval(timer);
}

async function jsHeap(page) {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Performance.enable');
  const { metrics } = await cdp.send('Performance.getMetrics');
  await cdp.detach();
  return metrics.find((m) => m.name === 'JSHeapUsedSize').value / 1024 / 1024;
}

const xvfb = spawn('Xvfb', [display, '-screen', '0', '1600x1000x24'], { stdio: 'ignore' });
await sleep(800);
const env = (config) => ({ ...process.env, WAYLAND_DISPLAY: '', DISPLAY: display, XDG_CONFIG_HOME: config });

const config = mkdtempSync(join(tmpdir(), 'voicaw-memory-'));
async function start() {
  const t0 = Date.now();
  const electron = spawn(electronBin,
    [join(root, 'electron/main.js'), '--no-sandbox', '--enable-automation', `--remote-debugging-port=${cdpPort}`],
    { env: env(config), stdio: 'ignore' });
  let page = null;
  const stopWatching = watchSpawns(electron.pid, t0, () => page);
  let app;
  for (let i = 0; i < 300 && !app; i++) {
    await sleep(50);
    try { app = await chromium.connectOverCDP(`http://127.0.0.1:${cdpPort}`); } catch { /* not yet */ }
  }
  for (let i = 0; i < 600 && !page; i++) {
    page = app.contexts().flatMap((c) => c.pages()).find((p) => p.url().startsWith('voicaw://app/')) ?? null;
    if (!page) await sleep(25);
  }
  return { electron, app, page, t0, tPage: Date.now() - t0, stopWatching };
}
async function stop(run) {
  run.stopWatching();
  await run.app.close().catch(() => {});
  run.electron.kill();
  await new Promise((resolve) => (run.electron.exitCode !== null ? resolve() : run.electron.on('exit', resolve)));
}

// The native test's own messages, so both apps draw the same chat.
const source = readFileSync(join(root, 'native-test/src/messages.rs'), 'utf8');
const texts = [...source.slice(source.indexOf('const TEXTS')).split('];')[0].matchAll(/"((?:\\.|[^"\\])*)"/gs)]
  .map(([, t]) => JSON.parse(`"${t.replace(/\\\n\s*/g, '')}"`));

let run;
try {
  const browser = await launchChrome();
  const ann = await signUp(browser, 'ann');
  const bob = await signUp(browser, 'bob');
  await makeFriends(ann, bob);
  await openChat(bob.page, ann.id);
  await bob.page.click('#dm-input');
  for (let i = 0; i < 300; i++) {
    await bob.page.keyboard.insertText(texts[(i * 7 + Math.floor(i / 10)) % 10]);
    await bob.page.keyboard.press('Enter');
    await sleep(60);
  }
  await sleep(3000);
  await browser.close();
  run = await start();
  await run.page.waitForSelector('input[placeholder="Username"]', { timeout: 30000 });
  await run.page.fill('input[placeholder="Username"]', ann.name);
  await run.page.fill('input[placeholder="Password"]', ann.password);
  const tLogin = Date.now();
  await run.page.click('button:has-text("Login")');
  await run.page.waitForSelector('#dm-main', { timeout: 30000 });
  console.log(`\nlogged in after ${Date.now() - tLogin} ms`);
  await sleep(5000);
  report('logged in, idle', processes(run.electron.pid), await jsHeap(run.page));

  // In-app navigation (no reload), as clicking the DM would.
  await run.page.evaluate((id) => {
    history.pushState({}, '', `/dm/${id}`);
    dispatchEvent(new PopStateEvent('popstate'));
  }, bob.id);
  await run.page.waitForSelector('#dm-input', { timeout: 20000 });
  await sleep(4000);
  report('the 300-message chat open', processes(run.electron.pid), await jsHeap(run.page));

  // Ten seconds of frames while xinput.py turns the wheel for eight, as the native test does.
  const cpu = () => processes(run.electron.pid).reduce((sum, { pid }) => {
    try {
      const f = readFileSync(`/proc/${pid}/stat`, 'utf8').split(') ')[1].split(' ');
      return sum + (Number(f[11]) + Number(f[12])) / 100;
    } catch { return sum; }
  }, 0);
  const shot = (name) => execFileSync('import', ['-window', 'root', join(process.env.OUT, name)], { env: env(config) });
  shot('electron-before.png');
  const before = cpu();
  const frames = run.page.evaluate(() => new Promise((resolve) => {
    const times = [];
    const t0 = performance.now();
    let last = t0;
    const tick = (now) => {
      times.push(now - last);
      last = now;
      if (now - t0 > 10000) resolve(times.slice(1).sort((a, b) => a - b)); else requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }));
  await sleep(1000);
  const wheel = spawn('python3', [join(root, 'native-test/xinput.py'), 'wheel-up', '900', '500', '8'], { env: env(config), stdio: 'inherit' });
  await new Promise((resolve) => wheel.on('exit', resolve));
  shot('electron-after.png');
  const f = await frames;
  console.log(`\nscrolling: ${f.length} frames in 10 s, median ${f[f.length >> 1].toFixed(1)} ms, 99th ${f[Math.floor(f.length * 0.99)].toFixed(1)} ms, worst ${f.at(-1).toFixed(1)} ms; processor time ${(cpu() - before).toFixed(1)} s`);
  report('after scrolling', processes(run.electron.pid), await jsHeap(run.page));
} finally {
  if (run) await stop(run).catch(() => {});
  xvfb.kill();
}
