// Reading a chat on one device clears it on the others, live (no reload): Bob logged in on two
// browsers; a DM from Alice lights its dot on both, Bob opens it on one and the other's dot goes;
// a guild message mentioning him puts the rail's dot and mention badge up on both, he reads the
// channel on one and both go from the other (server: dm_read / guild_channel_read).
//   node e2e/serve.mjs &   then   node e2e/readsync.mjs [screenshot dir]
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

const gone = (page, selector, what) => page.waitForSelector(selector, { state: 'detached', timeout: 5000 })
  .then(() => check(true, what), () => check(false, what));

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob');
  await makeFriends(alice, bob);
  const other = await logIn(browser, bob.name, bob.password);
  await bob.page.goto(`${BASE}/dm`);
  await other.goto(`${BASE}/dm`);
  await bob.page.waitForSelector('#dm-sidebar');
  await other.waitForSelector('#dm-sidebar');

  // A DM.
  await openChat(alice.page, bob.id);
  await send(alice.page, 'are you there?');
  const dmDot = `#dm-sidebar a[href="/dm/${alice.id}"] .userdot.active`;
  await bob.page.waitForSelector(dmDot, { timeout: 10000 });
  await other.waitForSelector(dmDot, { timeout: 10000 });
  check(true, 'a DM lights its dot on both devices');
  await shot(other, '1-dm-unread');
  await openChat(bob.page, alice.id);
  await bob.page.waitForSelector('text=are you there?');
  await gone(other, dmDot, 'read on one device: the other device\'s dot goes, without a reload');
  await shot(other, '2-dm-read');

  // A guild channel, with a mention.
  const guild = await call(alice.page, 'POST', '/guilds', { name: 'Reads' });
  const channel = guild.channels.find((c) => c.type === 'text') ?? guild.channels[0];
  const invite = await call(alice.page, 'POST', `/guilds/${guild.id}/invites`);
  await call(bob.page, 'POST', `/invites/${invite.code}`);
  await bob.page.goto(`${BASE}/dm`);
  const railDot = `.nav-item:has(a[aria-label="Reads"]) .dot.visible`;
  const railBadge = `.nav-item:has(a[aria-label="Reads"]) .rail-mention-badge`;
  await other.waitForSelector('a[aria-label="Reads"]', { timeout: 10000 });
  await call(alice.page, 'POST', `/channels/${channel.id}/messages`, { content: `<@${bob.id}> look at this` });
  for (const page of [bob.page, other]) {
    await page.waitForSelector(railDot, { timeout: 10000 });
    await page.waitForSelector(railBadge, { timeout: 10000 });
  }
  check(true, 'a mention puts the rail dot and badge up on both devices');
  await shot(other, '3-guild-unread');
  await bob.page.goto(`${BASE}/guild/${guild.id}/${channel.id}`);
  await bob.page.waitForSelector('text=look at this', { timeout: 10000 });
  await gone(other, railBadge, "read on one device: the other's mention badge goes");
  await gone(other, railDot, "read on one device: the other's rail dot goes");
  await shot(other, '4-guild-read');
  console.log('all good');
} finally {
  await browser.close();
}
