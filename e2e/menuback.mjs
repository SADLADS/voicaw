// Phone: Back closes a menu (hooks/useBackCloses.js useBackClosesWhile) and nothing else: a held
// message's actions, a held conversation's menu and its submenu, a guild's header menu, your own
// menu. Closed another way, or left by an item that goes elsewhere, no entry stays behind.
//   node e2e/serve.mjs &   then   node e2e/menuback.mjs [screenshot dir]
import { mkdirSync } from 'fs';
import { launchChrome, signUp, openChat, send, devices, makeFriends } from './helpers.mjs';

const dir = process.argv[2];
if (dir) mkdirSync(dir, { recursive: true });
const shot = async (page, name) => { if (dir) await page.screenshot({ path: `${dir}/${name}.png` }); };
let failures = 0;
function check(ok, what) {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);
  if (!ok) failures++;
}

const pane = (page) => page.evaluate(() => (document.querySelector('.main-wrapper.pane-content') ? 'content'
  : document.querySelector('.main-wrapper.pane-list') ? 'list' : 'none'));
const settle = async (page) => {
  await page.waitForTimeout(300);
  await page.waitForFunction(() => !document.querySelector('.main-wrapper.panes-moving'), null, { timeout: 3000 });
  await page.waitForTimeout(200);
};
const back = async (page) => {
  await page.evaluate(() => history.back());
  await settle(page);
};
const count = (page, selector) => page.locator(selector).count();
async function hold(page, locator) {
  const box = await locator.boundingBox();
  const cdp = await page.context().newCDPSession(page);
  const at = { x: box.x + box.width / 2, y: box.y + Math.min(box.height / 2, 20) };
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [at] });
  await page.waitForTimeout(700);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await cdp.detach();
  await page.waitForSelector('.action-sheet');
}

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob', devices['Pixel 7']);
  await makeFriends(alice, bob);
  await openChat(alice.page, bob.id);
  await send(alice.page, 'hold me');
  const page = bob.page;
  page.on('pageerror', (e) => { console.log('[bob] page error:', e.message); failures++; });
  await openChat(page, alice.id);
  const message = page.locator('.dm-message-content', { hasText: 'hold me' });
  await message.waitFor();
  await settle(page);

  await hold(page, message);
  await shot(page, '1-message');
  await back(page);
  check(await count(page, '.action-sheet') === 0, "Back closes a message's actions");
  check(await pane(page) === 'content', 'and stays in the chat');

  await hold(page, message);
  await page.touchscreen.tap(200, 60); // the dimmed page
  await page.waitForSelector('.action-sheet', { state: 'detached' });
  await page.waitForTimeout(700);
  await back(page);
  check(await pane(page) === 'list', 'closed by a tap outside, Back shows the list');

  const row = page.locator(`.dm-user[href="/dm/${alice.id}"]`);
  await hold(page, row);
  await page.locator('.action-sheet-item[aria-haspopup="menu"]').first().tap();
  await page.waitForSelector('.context-sheet-back');
  await shot(page, '2-submenu');
  await back(page);
  check(await count(page, '.context-sheet') === 1 && await count(page, '.context-sheet-back') === 0, 'Back from a submenu shows the menu');
  await back(page);
  check(await count(page, '.action-sheet') === 0 && await pane(page) === 'list', "Back closes a conversation's menu, on the list");

  await page.locator('.user-panel button').first().tap();
  await page.waitForSelector('.user-menu');
  await back(page);
  check(await count(page, '.user-menu') === 0 && await pane(page) === 'list', 'Back closes your own menu');

  // A guild's header menu.
  const guild = await page.evaluate(async () => {
    const { default: api } = await import('/src/utils/api.js');
    return (await api.post('/guilds', { name: 'Menus' })).data;
  }).catch((e) => { console.log('guild:', e.message); return null; });
  const id = guild?.id ?? guild?.guild?.id;
  check(Boolean(id), 'made a guild');
  await page.goto(new URL(`/guild/${id}`, page.url()).href);
  await page.waitForSelector('.guild-header-button', { state: 'attached' });
  await settle(page);
  if (await pane(page) === 'content') await back(page);
  await page.tap('.guild-header-button');
  await page.waitForSelector('.guild-header .guild-menu');
  await back(page);
  check(await count(page, '.guild-header .guild-menu') === 0 && await pane(page) === 'list', "Back closes a guild's menu");
} finally {
  await browser.close();
}
console.log(failures ? `${failures} failed` : 'all ok');
process.exit(failures ? 1 : 0);
