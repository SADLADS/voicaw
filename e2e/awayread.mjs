// A chat left open behind another window isn't read: Bob on two browsers, with a DM (then a guild
// channel) open on the first while its window isn't focused. Alice's message lights its dot on
// both; coming back to the window reads it, on both, with the New divider above it. Then the phone
// notifications setting: saved, and shown in dark, light and Slack, English and Russian, and on a
// phone.
//   node e2e/serve.mjs &   then   node e2e/awayread.mjs [screenshot dir]
import { mkdirSync } from 'node:fs';
import { BASE, launchChrome, signUp, openChat, send, makeFriends } from './helpers.mjs';

const dir = process.argv[2];
if (dir) mkdirSync(dir, { recursive: true });
const shot = (page, name) => dir && page.screenshot({ path: `${dir}/${name}.png` });

const check = (ok, what) => {
  if (!ok) throw new Error(what);
  console.log(`ok - ${what}`);
};

const call = (page, method, path, body) => page.evaluate(async ([m, p, b]) => {
  const res = await fetch(`/api${p}`, {
    method: m,
    headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid },
    body: b ? JSON.stringify(b) : undefined,
  });
  if (!res.ok) throw new Error(`${m} ${p}: ${res.status}`);
  return res.status === 204 ? null : res.json();
}, [method, path, body]);

async function logIn(browser, username, password) {
  const context = await browser.newContext({ viewport: { width: 1100, height: 750 } });
  const page = await context.newPage();
  page.on('pageerror', (e) => console.log(`[${username} 2] page error:`, e.message));
  await page.goto(`${BASE}/`);
  await page.fill('input[placeholder="Username"]', username);
  await page.fill('input[placeholder="Password"]', password);
  await page.click('button:has-text("Login")');
  await page.waitForSelector('#dm-main', { timeout: 20000 });
  return page;
}

// Playwright's pages always think they're focused.
const setFocus = (page, focused) => page.evaluate((value) => {
  document.hasFocus = () => value;
  window.dispatchEvent(new Event(value ? 'focus' : 'blur'));
}, focused);

const appears = (page, selector, what) => page.waitForSelector(selector, { timeout: 10000 })
  .then(() => check(true, what), () => check(false, what));
const gone = (page, selector, what) => page.waitForSelector(selector, { state: 'detached', timeout: 5000 })
  .then(() => check(true, what), () => check(false, what));
const stays = async (page, selector, what) => {
  await page.waitForTimeout(1000);
  check(await page.locator(selector).count() > 0, what);
};

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob');
  await makeFriends(alice, bob);
  const other = await logIn(browser, bob.name, bob.password);
  await other.goto(`${BASE}/dm`);
  await openChat(alice.page, bob.id);
  await openChat(bob.page, alice.id);
  await send(alice.page, 'seen at once');
  await bob.page.waitForSelector('text=seen at once');
  const dmDot = `#dm-sidebar a[href="/dm/${alice.id}"] .userdot.active`;
  await gone(other, dmDot, 'a DM open in front is read as it comes');

  await setFocus(bob.page, false);
  await send(alice.page, 'while in another window');
  await bob.page.waitForSelector('text=while in another window');
  await appears(bob.page, dmDot, 'open behind another window: its dot shows there');
  await appears(other, dmDot, 'and on the other device');
  await stays(bob.page, dmDot, 'and stays');
  await shot(bob.page, '1-dm-behind');
  await setFocus(bob.page, true);
  await gone(bob.page, dmDot, 'back at the window: read there');
  await gone(other, dmDot, 'and on the other device');
  await appears(bob.page, '.new-divider', 'with the New divider above it');
  await shot(bob.page, '2-dm-back');

  // A guild channel, with a mention.
  const guild = await call(alice.page, 'POST', '/guilds', { name: 'Reads' });
  const channel = guild.channels.find((c) => c.type === 'text') ?? guild.channels[0];
  const invite = await call(alice.page, 'POST', `/guilds/${guild.id}/invites`);
  await call(bob.page, 'POST', `/invites/${invite.code}`);
  await bob.page.goto(`${BASE}/guild/${guild.id}/${channel.id}`);
  await bob.page.waitForSelector('.guild-channel.active');
  await other.waitForSelector('a[aria-label="Reads"]', { timeout: 10000 });
  await bob.page.waitForTimeout(500);
  await setFocus(bob.page, false);
  await call(alice.page, 'POST', `/channels/${channel.id}/messages`, { content: `<@${bob.id}> look at this` });
  const badge = '.guild-channel.active .mention-badge';
  const railBadge = '.nav-item:has(a[aria-label="Reads"]) .rail-mention-badge';
  await appears(bob.page, badge, 'a mention in the open channel, behind another window: its badge shows');
  await appears(other, railBadge, 'and on the other device');
  await stays(other, railBadge, 'and stays');
  await shot(bob.page, '3-channel-behind');
  await setFocus(bob.page, true);
  await gone(bob.page, badge, 'back at the window: gone there');
  await gone(other, railBadge, 'and on the other device');

  // The setting.
  const select = '#phone-push-minutes';
  await bob.page.goto(`${BASE}/settings/notifications`);
  await bob.page.waitForSelector(select);
  check(await bob.page.inputValue(select) === '5', 'the setting starts at 5 minutes');
  await bob.page.selectOption(select, '2');
  await bob.page.waitForTimeout(500);
  await other.goto(`${BASE}/settings/notifications`);
  await other.waitForSelector(select);
  await other.waitForFunction((s) => document.querySelector(s).value === '2', select, { timeout: 5000 });
  check(true, 'saved to the account: the other device has it');
  for (const [name, theme, language] of [['dark', 'dark', 'en-GB'], ['light', 'light', 'ru'], ['slack', 'slack', 'en-GB'], ['familiar', 'familiar', 'ja']]) {
    await other.evaluate(([th, lang]) => { localStorage.setItem('theme', th); localStorage.setItem('voicaw-language', lang); }, [theme, language]);
    await other.reload();
    await other.locator(select).scrollIntoViewIfNeeded();
    await shot(other, `4-setting-${name}`);
  }
  await other.setViewportSize({ width: 390, height: 800 });
  await other.reload();
  await other.waitForSelector(select);
  await other.waitForTimeout(800); // the page slides in
  check(await other.locator(select).evaluate((el) => el.getBoundingClientRect().right <= innerWidth), 'the setting fits a phone');
  await other.locator(select).scrollIntoViewIfNeeded();
  await shot(other, '5-setting-phone');
  console.log('all good');
} finally {
  await browser.close();
}
