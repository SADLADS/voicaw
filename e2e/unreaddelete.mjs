// A DM deleted before it was read takes its unread badge with it, live and after a reload.
//   node e2e/serve.mjs &   then   node e2e/unreaddelete.mjs
import { launchChrome, signUp, openChat, send } from './helpers.mjs';

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob');
  await openChat(alice.page, bob.id);
  await bob.page.goto(new URL('/dm/friends', bob.page.url()).href);
  const badges = () => bob.page.locator('.unread, .has-unread, [class*="unread"]').count();
  await bob.page.waitForTimeout(500);
  const before = await badges();
  await send(alice.page, 'never mind');
  await bob.page.waitForFunction((n) => document.querySelectorAll('[class*="unread"]').length > n, before, { timeout: 10000 });
  const message = alice.page.locator('.each-dm-message-wrapper', { hasText: 'never mind' });
  await message.hover();
  await message.locator('.trash-button').click({ modifiers: ['Shift'] });
  await message.waitFor({ state: 'detached', timeout: 10000 });
  await bob.page.waitForFunction((n) => document.querySelectorAll('[class*="unread"]').length <= n, before, { timeout: 10000 });
  await bob.page.reload();
  await bob.page.waitForTimeout(1500);
  if (await badges() > before) throw new Error('the badge came back after a reload');
  console.log('unreaddelete: ok');
} catch (err) {
  console.error('unreaddelete: FAILED', err.message.split('\n')[0]);
  process.exitCode = 1;
} finally {
  await browser.close();
}
