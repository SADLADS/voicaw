// Sounds on an iPhone (made up: Chrome with an iPhone's user agent, so this checks what our code
// does, not what iOS does): no audio context from opening the app or tapping about, one for a
// sound that follows a tap, suspended again a few seconds later, and at once when hidden; a
// message doesn't ding in the page, and the page tells the service worker so.
//   node e2e/serve.mjs &   then   node e2e/iphonesounds.mjs
import { launchChrome, signUp, openChat, send, devices, BASE } from './helpers.mjs';

const { defaultBrowserType: _ignored, ...iphone } = devices['iPhone 14'];

function watchContexts() {
  window.__contexts = [];
  window.AudioContext = class extends AudioContext {
    constructor(...args) {
      super(...args);
      window.__contexts.push(this);
    }
  };
}
const states = (page) => page.evaluate(() => window.__contexts.map((c) => c.state).join());
async function expectStates(page, wanted, what, timeout = 2000) {
  await page.waitForFunction((w) => window.__contexts.map((c) => c.state).join() === w, wanted, { timeout })
    .catch(async () => { throw new Error(`${what}: expected "${wanted}", got "${await states(page)}"`); });
}

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob', iphone);
  await bob.page.context().addInitScript(watchContexts);
  await bob.page.goto(`${BASE}/settings#sounds`);
  await bob.page.waitForSelector('.sound-settings');
  await bob.page.locator('.sound-settings').tap({ position: { x: 2, y: 2 } });
  await bob.page.waitForTimeout(500);
  await expectStates(bob.page, '', 'opening and tapping');

  await bob.page.locator('[aria-label="Play User join"]').tap();
  await expectStates(bob.page, 'running', 'a sound');
  await expectStates(bob.page, 'suspended', 'after the sound', 8000);

  bob.page.on('framenavigated', (f) => process.env.DEBUG && console.log('navigated', f.url()));
  await bob.page.locator('[aria-label="Play User join"]').tap();
  await expectStates(bob.page, 'running', 'a second sound');
  await bob.page.evaluate(() => {
    Object.defineProperty(document, 'visibilityState', { value: 'hidden', configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
    delete document.visibilityState;
  });
  await expectStates(bob.page, 'suspended', 'hidden');

  // A message with another page open: the notification's to sound, not the page.
  await openChat(alice.page, 'bob');
  await send(alice.page, 'hello');
  await bob.page.waitForTimeout(2500);
  // (The page may have reloaded itself while "hidden", for an update: then there's none at all.)
  if ((await states(bob.page)).includes('running')) throw new Error('a message started the audio');
  const answer = await bob.page.evaluate(() => new Promise((resolve) => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = (e) => resolve(e.data);
    navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { action: 'handles-message-sound' }, ports: [port2] }));
  }));
  if (answer !== false) throw new Error(`the page says it dings: ${answer}`);
  console.log('iPhone sounds OK');
} finally {
  await browser.close();
}
