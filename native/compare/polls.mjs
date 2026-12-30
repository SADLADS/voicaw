// Making and changing polls in the native app, with somebody in today's: node native/compare/polls.mjs <folder for the pictures> [theme]
// (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome } from '../../e2e/helpers.mjs';
import { sideBySide, until } from './drive.mjs';
import { page as html, todaysPollDialog } from './message.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', theme = 'dark'] = process.argv.slice(2);
const { ann, does, line, open, close } = await pair(3379, ':112');
const browser = await launchChrome();
const folder = mkdtempSync(join(tmpdir(), 'voicaw-polls-'));
let app;
try {
  await does('write', ann, 'Hello');
  // High enough for all of the dialog.
  app = await open('one', theme, '', {}, { width: 620, height: 900 });
  const all = async () => does('read', ann);
  const last = async () => (await all()).at(-1);
  const read = (one) => JSON.parse(one.plaintext.slice('poll:v1:'.length));
  const picture = async (name) => { await wait(350); const path = join(out, `polls-${theme}-${name}.png`); await app.picture(path); return path; };
  const page = await browser.newPage({ viewport: { width: 620, height: 900 }, reducedMotion: 'reduce' });
  page.setDefaultTimeout(5000);
  const beside = async (name, inside) => {
    const ours = await picture(name);
    writeFileSync(join(folder, 'page.html'), html(theme, inside));
    await page.goto(`file://${join(folder, 'page.html')}`);
    // As AnswerBox does, once it's on a page.
    await page.evaluate(async () => { await document.fonts.ready; for (const box of document.querySelectorAll('textarea')) { box.style.height = 'auto'; box.style.height = `${box.scrollHeight + box.offsetHeight - box.clientHeight}px`; } });
    // It fades in.
    await wait(400);
    const [left, top, wide, high] = await app.place('dialog');
    const todays = await page.locator('.vc-dialog').boundingBox();
    const [today, native, both] = ['today', 'native', 'both'].map((whose) => join(out, `polls-${theme}-${name}-${whose}.png`));
    const size = `${Math.round(todays.width)}x${Math.round(todays.height)}`;
    await page.screenshot({ path: today, clip: { x: Math.round(todays.x), y: Math.round(todays.y), width: Math.round(todays.width), height: Math.round(todays.height) } });
    execFileSync('convert', [ours, '-crop', `${size}+${Math.round(left) - 1}+${Math.round(top) - 1}`, '+repage', '-background', 'black', '-extent', size, native]);
    console.log(`${both}: ${sideBySide(native, today, both).toFixed(1)}% differs; ${wide + 2} by ${high + 2}, today ${todays.width} by ${todays.height}`);
    check(Math.abs(todays.width - wide - 2) < 1.5 && Math.abs(todays.height - high - 2) < 3, `${name}: as large as today's`);
  };
  const make = async () => {
    await app.click('add');
    await app.place('menu');
    await app.key('Down');
    await app.key('Down');
    await app.key('Return');
    await app.place('dialog');
    await wait(400);
  };

  await make();
  await beside('new', await todaysPollDialog());
  // The question has the keyboard, and Tab goes to the answers and not to what's beside them.
  await app.key('Return');
  await app.type('Lunch?');
  await app.key('Tab');
  await app.type('Pizza');
  await app.key('Tab');
  await app.type('An answer that is so long that it takes more than one line of this dialog');
  await app.click('question');
  await beside('typed', await todaysPollDialog(null, ['Lunch?', 'Pizza', 'An answer that is so long that it takes more than one line of this dialog']));
  await app.click('add-row');
  await app.type('Soup');
  // That of the last one.
  await app.click('answer-emoji');
  await app.place('emoji-picker');
  await picture('picking');
  await app.key('Escape');
  await app.gone('emoji-picker');
  check(app.has('dialog'), 'Escape closes only the emoji');
  await app.click('answer-emoji');
  await app.place('emoji-picker');
  await app.type('pizza');
  await wait(200);
  await app.key('Return');
  await app.gone('emoji-picker');
  await app.place('no-emoji');
  await app.click('duration');
  await app.place('menu');
  await picture('lengths');
  await app.key('Escape');
  await app.gone('menu');
  await app.click('open');
  await picture('filled');
  await app.click('post');
  await app.gone('dialog');
  await until('it to arrive', async () => (await all()).length === 2);
  const one = await last();
  const made = read(one);
  const ids = made.o.map((it) => it.id);
  check(new Set([...ids, made.r]).size === 4 && [...ids, made.r].every((id) => /^[a-z0-9]{8}$/.test(id)), 'its answers and its round have ids of their own');
  check(JSON.stringify({ ...made, r: '', o: made.o.map(({ t, e }) => ({ t, e })) }) === JSON.stringify({ q: 'Lunch?', multi: false, open: true, r: '', d: 86400, o: [{ t: 'Pizza' }, { t: 'An answer that is so long that it takes more than one line of this dialog' }, { t: 'Soup', e: '🍕' }] }), 'a poll arrives as it was made');
  await until('the server to be told when it closes', async () => line.asked.some((what) => what.endsWith(`/polls/dm/${one.id}/timer`)));
  console.log('  ok   the server is told when it closes');

  // Changed: votes for what's as it was stay.
  const edit = async (of) => {
    const [left, top, wide] = await app.place('message-box');
    await app.move([left + wide / 2, top - 60]);
    await app.click('edit');
    await app.place('dialog');
    await wait(400);
    return of;
  };
  await edit();
  await beside('edit', await todaysPollDialog(one.plaintext));
  await app.key('Tab');
  await app.key('End');
  await app.type('!');
  await app.place('loses');
  await picture('loses');
  await app.click('post');
  await app.gone('dialog');
  await until('it to be changed', async () => read(await last()).o[0].t === 'Pizza!');
  const changed = read(await last());
  check(changed.o[0].id !== ids[0] && changed.o[1].id === ids[1] && changed.o[2].id === ids[2] && changed.r === made.r, 'only the answer that was changed starts again');
  await app.gone('dialog');

  // Out of reach: it's said, and the poll stays there to be tried again.
  await make();
  await app.type('Dinner?');
  await app.key('Tab');
  await app.type('Yes');
  line.cut();
  await wait(300);
  await app.key('Return');
  await app.place('trouble');
  await picture('failed');
  line.isGone = false;
  await app.key('Escape');
  await app.gone('dialog');
  await app.shows('one that could not be sent waits at the end', ([, , , unsent]) => unsent.length === 1);
  await until('it to be sent again', async () => { if (app.has('retry')) await app.click('retry'); await wait(700); return (await all()).length === 3; }, 20000);
  const again = await last();
  check(read(again).q === 'Dinner?', 'and is sent once it is tried again');
  await until('the server to be told of that one too', async () => line.asked.some((what) => what.endsWith(`/polls/dm/${again.id}/timer`)));
  console.log('  ok   the server is told when that one closes, too');

  // A low window: what the keyboard goes to is scrolled to.
  await app.close();
  app = await open('one', theme);
  await app.shows('the chat is there again', ([isKept, , texts]) => !isKept && texts.length === 3);
  await make();
  for (let more = 0; more < 5; more += 1) {
    if (!more) await app.click('add-row');
    else { await app.key('Tab'); await app.key('Return'); }
    await app.type(`Answer ${more + 3}`);
  }
  await wait(300);
  await picture('low');
  const inside = async (name) => {
    const [, top, , high] = await app.place('dialog');
    const [, y, , tall] = await app.place(name);
    check(y >= top + 40 && y + tall <= top + high - 55, `${name} is seen, when the keyboard is there`);
  };
  await inside('answer');
  for (const name of ['add-row', 'duration', 'multi', 'open', 'hidden']) { await app.key('Tab'); await wait(200); await inside(name); }
  await picture('low-end');
  console.log('all good');
} catch (error) {
  await app?.picture(join(out, 'polls-failed.png')).catch(() => {});
  console.log(app?.log().split('\n').slice(-5).join('\n').slice(-1500));
  throw error;
} finally {
  await app?.close();
  await browser.close();
  await close();
  rmSync(folder, { recursive: true, force: true });
}
