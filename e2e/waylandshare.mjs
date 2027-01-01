// Sharing your screen where the system asks what to share (the Linux desktop app on Wayland,
// desktop.systemPicker), with a stand-in for the desktop app's bridge: the small Go Live dialog
// with "Share sound", never our own list of screens (each listing would open the system's
// picker), one getDisplayMedia per share, cancelling says nothing and asks no more. Every
// theme, every language. The real portal needs a Wayland desktop.
//   node e2e/serve.mjs &   then   node e2e/waylandshare.mjs [screenshot dir]
import { launchChrome, signUp, fakeMicArgs, BASE } from './helpers.mjs';

const shots = process.argv[2];
let failures = 0;
const check = (ok, what) => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);
  if (!ok) failures += 1;
};

function fakeBridge() {
  window.__calls = { sources: 0, sound: 0, display: 0, cancel: false };
  const bridge = {
    platform: 'linux',
    systemPicker: true,
    getScreenSound: async () => { window.__calls.sound += 1; return { canShareSound: true, soundFrom: 'device' }; },
    getScreenSources: async () => { window.__calls.sources += 1; return { canShareSound: true, soundFrom: 'device', sources: [], games: [] }; },
  };
  // Everything else the app calls does nothing (as e2e/gamecapture.mjs).
  const nothing = new Set(['login', 'processSound', 'gameCapture', 'saveFile', 'downloads', 'spelling', 'then']);
  window.voicawDesktop = new Proxy(bridge, {
    get: (target, key) => {
      if (key in target) return target[key];
      if (nothing.has(key) || typeof key === 'symbol') return undefined;
      return String(key).startsWith('on') ? () => () => {} : async () => null;
    },
  });
  const original = navigator.mediaDevices.getDisplayMedia.bind(navigator.mediaDevices);
  navigator.mediaDevices.getDisplayMedia = async (options) => {
    window.__calls.display += 1;
    window.__calls.audio = options.audio;
    if (window.__calls.cancel) throw new DOMException('Invalid state', 'AbortError');
    return original(options);
  };
}

const browser = await launchChrome({ args: [...fakeMicArgs(), '--auto-select-desktop-capture-source=Entire screen'] });
try {
  const alice = await signUp(browser, 'alice');
  const a = alice.page;
  await a.click('button[aria-label="Add a guild"]');
  await a.fill('#new-guild-name', 'Wayland Test');
  await a.click('button:has-text("Create")');
  await a.waitForSelector('#dm-input');
  await a.click('.guild-header-button');
  await a.click('text=Create Channel');
  await a.click('label:has-text("Voice")');
  await a.fill('#channel-name', 'Lounge');
  await a.click('button:has-text("Create channel")');
  await a.waitForSelector('.voice-view-join');
  const url = a.url();

  await a.addInitScript(fakeBridge);
  const join = async () => {
    await a.goto(url.startsWith('http') ? url : `${BASE}${url}`);
    await a.click('.voice-view-join');
    await a.waitForSelector('.voice-bar-status.connected', { timeout: 20000 });
  };
  const calls = () => a.evaluate(() => window.__calls);
  const button = '.screen-share-toggle >> nth=0';
  const dialog = '.go-live-dialog';

  await join();
  await a.click(button);
  await a.waitForSelector(`${dialog} .screen-picker-sound`);
  check(await a.locator('.screen-picker').count() === 0, 'the small dialog, not our list of screens');
  check(/Your system asks/.test(await a.textContent(dialog)), 'it says the system asks');
  await a.waitForTimeout(5000); // longer than our list's refresh
  check((await calls()).sources === 0, 'nothing listed while it\'s open');

  await a.evaluate(() => { window.__calls.cancel = true; });
  await a.click(`${dialog} button:has-text("Go Live")`);
  await a.waitForTimeout(5000);
  const cancelled = await calls();
  check(cancelled.display === 1 && cancelled.sources === 0, `cancelled: asked once, not again (${JSON.stringify(cancelled)})`);
  check(cancelled.audio === false, 'the sound isn\'t asked of getDisplayMedia');
  check(await a.locator('.stream-view').count() === 0 && await a.locator('.voice-error, .toast').count() === 0, 'cancelled: no stream, no error');

  await a.evaluate(() => { window.__calls.cancel = false; });
  await a.click(button);
  await a.click(`${dialog} .screen-picker-sound`);
  await a.click(`${dialog} button:has-text("Go Live")`);
  await a.waitForSelector('.stream-view video', { timeout: 20000 });
  await a.waitForTimeout(5000);
  const shared = await calls();
  check(shared.display === 2 && shared.sources === 0, 'then shared, asked once');

  for (const [theme, language] of [['dark', 'en-GB'], ['light', 'ru'], ['slack', 'ja'], ['familiar', 'th'], ['halloween', 'en-GB'], ['christmas', 'en-GB']]) {
    await a.evaluate(([th, lang]) => { localStorage.setItem('theme', th); localStorage.setItem('voicaw-language', lang); }, [theme, language]);
    await join();
    await a.click(button);
    await a.waitForSelector(`${dialog} .screen-picker-sound`);
    const fits = await a.evaluate((d) => { const e = document.querySelector(d); return e.scrollWidth <= e.clientWidth; }, dialog);
    check(fits, `fits in ${theme}, ${language}`);
    if (shots) await a.screenshot({ path: `${shots}/${theme}-${language}.png` });
  }
} finally {
  await browser.close();
}
process.exit(failures ? 1 : 0);
