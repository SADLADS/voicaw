// "@time" in the message box (Timestamps in docs/messages.md): "@ti" offers @time after the
// people; "@time" alone lists the seven formats for now, then the person whose name starts with
// "time" (still mentionable); "@time tomorrow 8pm" previews that time, the picked format goes in
// as a chip, and Bob sees it; words that aren't a time give a hint and Enter still sends. Light
// theme; phone: a tap picks.
//   node e2e/serve.mjs &   then   node e2e/timeshortcut.mjs [screenshot dir]
import { mkdirSync } from 'node:fs';
import { launchChrome, signUp, openChat, devices } from './helpers.mjs';

const dir = process.argv[2];
if (dir) mkdirSync(dir, { recursive: true });
const shot = (page, name) => (dir ? page.screenshot({ path: `${dir}/${name}.png` }) : null);
let failures = 0;
const check = (ok, what) => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);
  if (!ok) failures++;
};

const options = (page) => page.locator('.mention-suggestions [role=option]').allTextContents();

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice');
  // Someone whose name starts with "time".
  const tim = await signUp(browser, 'time');
  const a = alice.page;
  await openChat(a, tim.id);
  await openChat(tim.page, alice.id);

  await a.click('#dm-input');
  await a.keyboard.type('see you @ti');
  await a.waitForSelector('.mention-suggestions');
  let list = await options(a);
  check(list.length === 2 && list[0].startsWith(tim.name) && list[1].startsWith('@time'), `"@ti": ${tim.name}, then @time (${list.join(' | ')})`);
  await shot(a, 'prefix');

  await a.keyboard.type('me');
  list = await options(a);
  check(list.length === 8, `"@time": seven formats and the person (${list.length})`);
  check(list[7].startsWith(tim.name), `${tim.name} after the formats`);
  check(await a.locator('.mention-suggestions-section:has-text("Members")').count() === 1, 'under Members');
  await shot(a, 'time-alone');

  await a.keyboard.type(' tomorrow 8pm');
  list = await options(a);
  check(list.length === 7, `"@time tomorrow 8pm": seven formats (${list.length})`);
  check(list.some((s) => /^(20:00|8:00\sPM)Short time$/.test(s)), 'Short time reads 20:00');
  check((await a.textContent('.mention-suggestions .emoji-suggestions-title')).includes('tomorrow 8pm'), 'the title names the words');
  const box = await a.locator('.mention-suggestions').boundingBox();
  const input = await a.locator('#dm-input').boundingBox();
  check(box.y + box.height <= input.y + 2, 'the list sits above the box');
  await shot(a, 'tomorrow');
  await a.keyboard.press('ArrowDown');
  await a.keyboard.press('ArrowDown');
  await a.keyboard.press('Enter');
  check(!(await a.$('.mention-suggestions')), 'picking closes the list');
  const chip = a.locator('#dm-input .editor-timestamp');
  check(/^in \d+ hours$|^in (a|1) day$/.test(await chip.textContent()), `the box shows the chip "${await chip.textContent()}"`);
  check((await a.textContent('#dm-input')).startsWith('see you '), 'the words before stay');
  await shot(a, 'chip');
  await a.keyboard.press('Enter');
  const seen = tim.page.locator('.message-scroller time.timestamp');
  await seen.first().waitFor({ timeout: 10000 });
  const title = await seen.first().getAttribute('title');
  check(/(20:00|8:00\sPM)$/.test(title), `the other side sees it, 20:00 on hover ("${title}")`);

  // A mention of the person from "@time".
  await a.keyboard.type('@time');
  await a.waitForSelector('.mention-suggestions');
  await a.click(`.mention-suggestions [role=option]:has-text("${tim.name}")`);
  check((await a.textContent('#dm-input .mention')) === `@${tim.name}`, 'clicking the person mentions them');

  // Words that aren't a time: a hint, nothing picked, Enter sends.
  await a.keyboard.type(' @time is running out');
  await a.waitForSelector('.mention-suggestions-hint');
  check(true, 'words that aren\'t a time show the hint');
  await shot(a, 'hint');
  await a.keyboard.press('Enter');
  await tim.page.locator('.message-scroller .dm-message-content:has-text("is running out")').waitFor({ timeout: 10000 });
  check(true, 'Enter still sends');

  // Light theme.
  await a.evaluate(() => localStorage.setItem('theme', 'light'));
  await a.reload();
  await a.waitForSelector('#dm-input');
  await a.click('#dm-input');
  await a.keyboard.type('@time friday noon');
  await a.waitForSelector('.mention-suggestions');
  await shot(a, 'light');
  await a.keyboard.press('Escape');
  check(!(await a.$('.mention-suggestions')), 'Escape closes it');

  // Phone: a tap picks.
  const carol = await signUp(browser, 'carol', { ...devices['Pixel 7'] });
  const c = carol.page;
  await openChat(c, alice.id);
  await c.tap('#dm-input');
  await c.keyboard.type('@time in 2 hours');
  await c.waitForSelector('.mention-suggestions');
  const fits = await c.locator('.mention-suggestions').evaluate((el) => el.getBoundingClientRect().right <= window.innerWidth);
  check(fits, 'the list fits the phone');
  await shot(c, 'phone');
  await c.tap('.mention-suggestions [role=option] >> nth=2');
  await c.locator('#dm-input .editor-timestamp').waitFor();
  check(/^in 2 hours$/.test(await c.textContent('#dm-input .editor-timestamp')), 'a tap puts the chip in');
} catch (err) {
  console.error('timeshortcut: FAILED', err.message.split('\n')[0]);
  failures++;
} finally {
  await browser.close();
}
console.log(failures ? `timeshortcut: ${failures} FAILED` : 'timeshortcut: ok');
process.exitCode = failures ? 1 : 0;
