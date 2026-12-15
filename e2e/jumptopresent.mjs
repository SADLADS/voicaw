// Jump to present: in a DM (no older history after a jump there, it only depends on how far up
// you've scrolled), it shows once you're two screens up, adds no second scrollbar (laid over
// the bottom of the list), lifts the typing line above it, and takes you back to the newest
// message. Desktop and phone.
//   node e2e/serve.mjs &   then   node e2e/jumptopresent.mjs [screenshot dir]
import { mkdirSync } from 'fs';
import { join } from 'path';
import { launchChrome, signUp, openChat, makeFriends, devices } from './helpers.mjs';

const dir = process.argv[2];
if (dir) mkdirSync(dir, { recursive: true });
const shot = (page, name) => (dir ? page.screenshot({ path: join(dir, `${name}.png`) }) : null);

// Four lines a message, so a few dozen fill several screens.
async function sendTall(page, text) {
  await page.click('#dm-input');
  for (let line = 0; line < 4; line += 1) {
    if (line) await page.keyboard.press('Shift+Enter');
    await page.keyboard.type(line ? `${text}, line ${line + 1}` : text);
  }
  await page.keyboard.press('Enter');
}

const check = (ok, what) => {
  if (!ok) throw new Error(what);
  console.log(`  ok: ${what}`);
};

// The list, the wrapper around it and the bar, measured in the page.
const measure = (page) => page.evaluate(() => {
  const scroller = document.querySelector('.message-scroller');
  const wrapper = document.querySelector('.dm-message-wrapper');
  const bar = document.querySelector('.jump-to-present');
  return {
    below: scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight,
    view: scroller.clientHeight,
    wrapperOverflow: wrapper.scrollHeight - wrapper.clientHeight,
    bar: Boolean(bar),
    barInScroller: bar ? scroller.contains(bar) : false,
    barBottom: bar ? bar.getBoundingClientRect().bottom : null,
    wrapperBottom: wrapper.getBoundingClientRect().bottom,
  };
});

const scrollUp = (page, px) => page.evaluate((by) => {
  document.querySelector('.message-scroller').scrollTop -= by;
}, px);

async function run(page, label, otherPage) {
  await page.waitForSelector('text=message 59', { timeout: 20000 });
  await page.waitForTimeout(500);
  let m = await measure(page);
  check(!m.bar && m.below < 40, `${label}: at the bottom, no bar`);

  await scrollUp(page, m.view);
  await page.waitForTimeout(200);
  m = await measure(page);
  check(!m.bar, `${label}: one screen up, still no bar`);

  await scrollUp(page, m.view * 2);
  await page.waitForTimeout(200);
  m = await measure(page);
  check(m.bar, `${label}: more than two screens up (${m.below}px below, ${m.view}px view), the bar shows`);
  check(!m.barInScroller, `${label}: the bar isn't in the scroller`);
  check(m.wrapperOverflow <= 0, `${label}: no second scrollbar (wrapper overflow ${m.wrapperOverflow})`);
  check(Math.abs(m.barBottom - m.wrapperBottom) < 1, `${label}: the bar sits at the list's bottom`);

  if (otherPage) {
    // The other side typing: the typing line goes above the bar, not under it.
    await otherPage.click('#dm-input');
    await otherPage.keyboard.type('typing…');
    await page.waitForSelector('.typing-indicator:not(:empty)', { timeout: 10000 });
    const overlap = await page.evaluate(() => {
      const typing = document.querySelector('.typing-indicator').getBoundingClientRect();
      const bar = document.querySelector('.jump-to-present').getBoundingClientRect();
      return typing.bottom - bar.top;
    });
    check(overlap <= 1, `${label}: the typing line is above the bar`);
    await shot(page, `${label}-bar-typing`);
    await otherPage.keyboard.press('Control+A');
    await otherPage.keyboard.press('Backspace');
  } else {
    await shot(page, `${label}-bar`);
  }

  await page.click('.jump-to-present button');
  await page.waitForTimeout(300);
  m = await measure(page);
  check(!m.bar && m.below < 40, `${label}: Jump to present goes to the newest message, bar gone`);
  await shot(page, `${label}-after`);
}

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob');
  await makeFriends(alice, bob);
  await openChat(alice.page, bob.id);
  await openChat(bob.page, alice.id);
  for (let i = 0; i < 60; i += 1) await sendTall(alice.page, `message ${i}`);
  await bob.page.waitForSelector('text=message 59', { timeout: 20000 });

  console.log('desktop');
  await run(bob.page, 'desktop', alice.page);

  console.log('phone');
  const phone = await signUp(browser, 'carol', devices['Pixel 7']);
  await makeFriends(alice, phone);
  await openChat(alice.page, phone.id);
  for (let i = 0; i < 60; i += 1) await sendTall(alice.page, `message ${i}`);
  await openChat(phone.page, alice.id);
  await run(phone.page, 'phone');

  console.log('jumptopresent: ok');
} catch (err) {
  console.error('jumptopresent: FAILED', err.message.split('\n')[0]);
  process.exitCode = 1;
} finally {
  await browser.close();
}
