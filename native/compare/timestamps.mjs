// The timestamps dialog of the native app beside today's, and what it puts in the box: node native/compare/timestamps.mjs <folder for the pictures> [theme]
// (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome } from '../../e2e/helpers.mjs';
import { sideBySide, until } from './drive.mjs';
import { page as html, todaysTimestampDialog } from './message.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', theme = 'dark'] = process.argv.slice(2);
const { ann, does, open, close } = await pair(3376, ':109');
const browser = await launchChrome();
const folder = mkdtempSync(join(tmpdir(), 'voicaw-times-'));
let app;
try {
  await does('write', ann, 'Hello');
  app = await open('one', theme, '', {}, { width: 620, height: 800 });
  await app.shows('the chat', ([, , texts]) => texts.length === 1);
  await wait(300);
  const all = async () => does('read', ann);
  const picture = async (name) => { await wait(350); const path = join(out, `timestamps-${theme}-${name}.png`); await app.picture(path); return path; };
  const begin = async () => {
    await app.click('add');
    await app.place('menu');
    await app.key('Up');
    await app.key('Return');
    await app.place('dialog');
    await wait(400);
  };
  const sent = async (count) => {
    await app.key('Return');
    await until('it to arrive', async () => (await all()).length === count);
    return (await all()).at(-1).plaintext;
  };
  const seconds = (when) => Math.floor(new Date(when).getTime() / 1000);

  // As it opens: the next full hour, and the day has the keyboard.
  await begin();
  const next = Math.ceil(Date.now() / 3600000) * 3600;
  await app.key('Return');
  await app.gone('dialog');
  const first = await sent(2);
  check(first.trim() === `<t:${next}:f>`, `it starts at the next full hour (${first.trim()})`);

  // Typed a part at a time, each going on to the next.
  await begin();
  await app.type('09102031');
  await app.key('Tab');
  await app.type('1805');
  const page = await browser.newPage({ viewport: { width: 620, height: 800 }, reducedMotion: 'reduce' });
  page.setDefaultTimeout(5000);
  const beside = async (name, style) => {
    const ours = await picture(name);
    writeFileSync(join(folder, 'page.html'), html(theme, await todaysTimestampDialog('2031-10-09', '18:05', style)));
    await page.goto(`file://${join(folder, 'page.html')}`);
    await page.evaluate(() => document.fonts.ready);
    // It fades in.
    await wait(400);
    const [left, top, wide, high] = await app.place('dialog');
    const todays = await page.locator('.vc-dialog').boundingBox();
    const [today, native, both] = ['today', 'native', 'both'].map((whose) => join(out, `timestamps-${theme}-${name}-${whose}.png`));
    const size = `${Math.round(todays.width)}x${Math.round(todays.height)}`;
    await page.screenshot({ path: today, clip: { x: Math.round(todays.x), y: Math.round(todays.y), width: Math.round(todays.width), height: Math.round(todays.height) } });
    execFileSync('convert', [ours, '-crop', `${size}+${Math.round(left) - 1}+${Math.round(top) - 1}`, '+repage', '-background', 'black', '-extent', size, native]);
    console.log(`${both}: ${sideBySide(native, today, both).toFixed(1)}% differs; ${wide + 2} by ${high + 2}, today ${todays.width} by ${todays.height}`);
    check(Math.abs(todays.width - wide - 2) < 1.5 && Math.abs(todays.height - high - 2) < 3, `${name}: as large as today's`);
  };
  await beside('typed', 'f');
  // The formats are one stop for Tab, and the arrows go through them.
  await app.key('Tab');
  await app.key('Down');
  await app.key('Down');
  await beside('relative', 'R');
  await app.click('insert');
  await app.gone('dialog');
  await wait(200);
  await picture('inserted');
  // The box has the keyboard, after what was put in it.
  await app.type('then');
  const second = await sent(3);
  check(second === `<t:${seconds('2031-10-09T18:05')}:R> then`, `what's typed is what's sent (${second})`);

  // Picked: the calendar opens on the day that's chosen.
  await begin();
  await app.type('31012031');
  await app.key('Tab');
  await app.type('2130');
  await app.click('open-calendar');
  await app.place('calendar');
  await app.click('month-after');
  await picture('calendar');
  await app.key('Escape');
  await app.gone('calendar');
  check(app.has('dialog'), 'Escape closes only the calendar');
  await app.click('open-calendar');
  await app.place('calendar');
  await app.click('open-calendar');
  await app.gone('calendar');
  check(app.has('dialog'), 'its button closes it too');
  await app.click('open-calendar');
  await app.place('calendar');
  for (const key of ['Right', 'Down', 'Return']) await app.key(key);
  await app.gone('calendar');
  await app.click('open-times');
  await app.place('menu');
  await picture('times');
  // 00:00, then 00:30.
  await app.key('Down');
  await app.key('Down');
  await app.key('Return');
  await app.gone('menu');
  await app.click('insert');
  await app.gone('dialog');
  const third = await sent(4);
  check(third.trim() === `<t:${seconds('2031-02-08T00:30')}:f>`, `what's picked is what's sent (${third.trim()})`);

  // The list of times begins at the one that's chosen: its first row isn't midnight. The keyboard scrolls it as well.
  const hour = (said) => new Date(said.match(/\d+/)[0] * 1000).getHours();
  const pickFirst = async (count, ...keys) => {
    await begin();
    await app.type('09102031');
    await app.key('Tab');
    await app.type('2130');
    await app.click('open-times');
    const [x, y, width] = await app.place('menu');
    await wait(200);
    for (const key of keys) await app.key(key);
    await wait(200);
    await app.click([x + width / 2, y + 25]);
    await app.gone('menu');
    await app.click('insert');
    await app.gone('dialog');
    return hour(await sent(count));
  };
  const [chosen, atFirst, atLast] = [await pickFirst(5), await pickFirst(6, 'Down'), await pickFirst(7, 'Up')];
  check(chosen > 8, `the list begins at what's chosen (its first is at ${chosen})`);
  check(atFirst === 0 && atLast > 8, `the keyboard scrolls it (${atFirst}, ${atLast})`);

  // No such day, or a part that's empty: there's nothing to insert.
  await begin();
  await app.type('30022031');
  await until('no code', () => !app.has('code'));
  await picture('no-day');
  await app.key('Return');
  await wait(300);
  check(app.has('dialog'), "a day that isn't there can't be inserted");
  await app.key('Escape');
  await app.gone('dialog');
  check((await all()).length === 7, 'and nothing is sent');
  console.log('all good');
} catch (error) {
  await app?.picture(join(out, 'timestamps-failed.png')).catch(() => {});
  console.log(app?.log().split('\n').slice(-5).join('\n').slice(-1500));
  throw error;
} finally {
  await app?.close();
  await browser.close();
  await close();
  rmSync(folder, { recursive: true, force: true });
}
