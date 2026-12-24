// The native app's window beside today's app before logging in:
// node native/compare/window.mjs <folder for the pictures> (after: cargo build --features drive)
import { join } from 'node:path';
import { sideBySide, startNative } from './drive.mjs';
import { WEB, startToday } from './today.mjs';

const folder = process.argv[2] ?? '.';
const picture = (name) => join(folder, `window-${name}.png`);
const [today, app] = await Promise.all([startToday(), startNative()]);
try {
  const page = await today.open();
  await page.goto(WEB);
  await page.waitForSelector('button:has-text("Register")');
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: picture('today') });
  await app.picture(picture('native'));
  const differs = sideBySide(picture('native'), picture('today'), picture('both'));
  console.log(`${picture('both')}: ${differs.toFixed(1)}% differs`);
} finally {
  await Promise.all([today.close(), app.close()]);
}
