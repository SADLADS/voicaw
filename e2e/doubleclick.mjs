// Settings → Appearance → Double-click on a message (per device): nothing by default (a word is
// selected), Reply (reply bar, no word selected), React with an emoji picked in Settings (toggles:
// on, then off), kept after a reload; a link keeps its own double-click; a phone's double tap
// reacts, a single tap and a long press don't; dark and light Settings.
//   node e2e/serve.mjs &   then   node e2e/doubleclick.mjs [dir]
import { launchChrome, signUp, openChat, send, makeFriends, devices, BASE } from './helpers.mjs';

const dir = process.argv[2];
const shot = (page, name) => (dir ? page.screenshot({ path: `${dir}/${name}.png` }) : null);
const browser = await launchChrome();
const check = (ok, what) => {
  if (!ok) throw new Error(what);
  console.log(`  ok: ${what}`);
};
try {
  const alice = await signUp(browser, 'alice');
  const bob = await signUp(browser, 'bob', devices['Pixel 7']);
  await makeFriends(alice, bob);
  await openChat(alice.page, bob.id);
  await openChat(bob.page, alice.id);
  await send(alice.page, 'double click this sentence https://example.com/');
  const a = alice.page;
  const row = '.each-dm-message-wrapper:has-text("double click this")';
  const word = `${row} .message-text >> text=sentence`;
  await a.waitForSelector(row);
  const textBox = async () => {
    // A point in the word "this", away from the link.
    const box = await a.locator(row).locator('p').first().boundingBox();
    return { x: box.x + 60, y: box.y + box.height / 2 };
  };
  const dbl = async () => { const p = await textBox(); await a.mouse.dblclick(p.x, p.y); };
  const selection = () => a.evaluate(() => document.getSelection().toString().trim());
  const reactions = () => a.locator(`${row} .reaction-chip`).count();

  // Nothing: a word is selected, nothing else.
  await dbl();
  check((await selection()).length > 0, `default: the word is selected ("${await selection()}")`);
  check(!(await a.isVisible('.reply-bar')), 'default: no reply');
  check((await reactions()) === 0, 'default: no reaction');

  // Settings: Reply.
  await a.goto(`${BASE}/settings/appearance#double-click`);
  await a.waitForSelector('text=Double-click on a message');
  await a.locator('h5:has-text("Double-click on a message")').scrollIntoViewIfNeeded();
  await shot(a, 'settings-dark');
  await a.check('input[name="message-double-click"][value="reply"]');
  await openChat(a, bob.id);
  await a.waitForSelector(row);
  await a.evaluate(() => document.getSelection().removeAllRanges());
  await dbl();
  await a.waitForSelector('.reply-bar', { timeout: 3000 });
  check(true, 'reply: the reply bar shows');
  check((await selection()) === '', 'reply: no word selected');
  await shot(a, 'reply-desktop');
  await a.reload();
  await a.waitForSelector(row);
  // The link keeps its own double-click.
  const link = a.locator(`${row} a`).first();
  const lb = await link.boundingBox();
  const pages = a.context().pages().length;
  await a.mouse.dblclick(lb.x + 5, lb.y + lb.height / 2);
  await a.waitForTimeout(500);
  check(!(await a.isVisible('.reply-bar')), 'reply: not from the link');
  for (const p of a.context().pages().slice(pages)) await p.close();
  await a.bringToFront();

  // Settings: pick an emoji (also chooses React).
  await a.goto(`${BASE}/settings/appearance#double-click`);
  await a.waitForSelector('.double-click-emoji .status-emoji-button');
  await a.locator('.double-click-emoji').scrollIntoViewIfNeeded();
  await shot(a, 'before-pick');
  await a.click('.double-click-emoji .status-emoji-button');
  await a.waitForTimeout(500);
  await shot(a, 'picker');
  await a.fill('.emoji-picker input', 'tada');
  await a.waitForTimeout(400);
  await a.click('.emoji-picker-item >> nth=0');
  await a.waitForSelector('.emoji-picker', { state: 'detached' });
  check(await a.isChecked('input[name="message-double-click"][value="react"]'), 'picking an emoji chooses React');
  await shot(a, 'settings-react-dark');
  await a.evaluate(() => localStorage.setItem('theme', 'light'));
  await a.reload();
  await a.waitForSelector('.double-click-emoji .status-emoji-button img');
  await a.locator('h5:has-text("Double-click on a message")').scrollIntoViewIfNeeded();
  check(await a.isChecked('input[name="message-double-click"][value="react"]'), 'kept after a reload');
  await shot(a, 'settings-react-light');
  await a.evaluate(() => localStorage.removeItem('theme'));

  await openChat(a, bob.id);
  await a.waitForSelector(row);
  await dbl();
  await a.waitForSelector(`${row} .reaction-chip.mine img[alt="🎉"]`, { timeout: 5000 });
  check(true, 'react: 🎉 added');
  await bob.page.waitForSelector(`${row} .reaction-chip img[alt="🎉"]`, { timeout: 5000 });
  check(true, 'react: bob sees it');
  await shot(a, 'reacted-desktop');
  await a.waitForTimeout(700); // not a triple click
  await dbl();
  await a.waitForFunction((r) => !document.querySelector(`${r} .reaction-chip`), row.replace(':has-text("double click this")', ''), { timeout: 5000 }).catch(() => {});
  await a.waitForTimeout(500);
  check((await reactions()) === 0, 'react: a second double-click takes it off');

  // Phone: double tap reacts; a single tap and a long press don't.
  const b = bob.page;
  await b.evaluate(() => localStorage.setItem('messageDoubleClick', JSON.stringify({ action: 'react', emoji: '❤️' })));
  await b.reload();
  await b.waitForSelector(row);
  const bb = await b.locator(row).locator('p').first().boundingBox();
  const px = bb.x + 40; const py = bb.y + bb.height / 2;
  const bobChips = () => b.locator(`${row} .reaction-chip.mine`).count();
  await b.touchscreen.tap(px, py);
  await b.waitForTimeout(800);
  check((await bobChips()) === 0, 'phone: one tap does nothing');
  await b.touchscreen.tap(px, py);
  await b.waitForTimeout(80);
  await b.touchscreen.tap(px, py);
  await b.waitForSelector(`${row} .reaction-chip.mine`, { timeout: 5000 });
  check(true, 'phone: a double tap reacts');
  await shot(b, 'reacted-phone');
  // A long press opens the actions, never counting as a tap.
  const cdp = await b.context().newCDPSession(b);
  const point = [{ x: px, y: py }];
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: point });
  await b.waitForTimeout(700);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await b.waitForTimeout(150);
  await b.touchscreen.tap(px, py); // a tap right after: the long press's own tap mustn't pair with it
  await b.waitForTimeout(600);
  await shot(b, 'long-press-phone');
  check((await bobChips()) === 1, 'phone: a long press then a tap don\'t toggle it');
  console.log('doubleclick: ok');
} catch (err) {
  console.error('doubleclick: FAILED', err.message.split('\n')[0]);
  process.exitCode = 1;
} finally {
  await browser.close();
}
