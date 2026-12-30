// What's done with messages in the native app, to somebody in today's: node native/compare/acting.mjs <folder for the pictures> [theme]
// (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome } from '../../e2e/helpers.mjs';
import { sideBySide, until } from './drive.mjs';
import { page as html, todaysList } from './message.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', theme = 'dark'] = process.argv.slice(2);
const { ann, does, line, open, close } = await pair(3385, ':116');
const theirs = async () => does('read', ann);
const says = async () => (await theirs()).map((one) => one.plaintext ?? '').join();
const browser = await launchChrome();
const folder = mkdtempSync(join(tmpdir(), 'voicaw-acting-'));
let app;
try {
  app = await open('one', theme);
  const picture = async (name) => { await wait(350); await app.picture(join(out, `acting-${theme}-${name}.png`)); };
  const texts = (what, ...all) => app.shows(what, ([, , now]) => JSON.stringify(now) === JSON.stringify(all));
  // The last message with what's over it (`top`: where it starts), and today's list with `more`.
  const beside = async (name, top, more, typed) => {
    const all = (await theirs()).slice(-2).map((one, at, two) => ({ answers: at && one.parent_message_id === two[0].id ? 1 : null, by: one.sender_id === ann ? 1 : 2, name: one.sender_id === ann ? 'ann' : 'ben', at: one.timestamp, text: one.plaintext }));
    const [shown] = await todaysList(all, null, {}, { reactionNames: { 1: 'ann', 2: 'ben' }, focusedMsgId: 2, canPin: true, canReply: true, onTogglePin: () => {}, ...more });
    const page = await browser.newPage({ viewport: { width: 620, height: 600 }, reducedMotion: 'reduce' });
    const file = join(folder, 'page.html');
    writeFileSync(file, html(theme, shown.replace(/(id="edit-input-2"[^>]*>).*?(<\/div>)/s, (_, start, end) => `${start}<p>${typed}</p>${end}`)).replace('.dm-message-content { margin: 0; }', '').replace('<html ', '<html data-message-display="cozy" ').replace('</style><body>', ' .message-scroller { height: 600px; } #at { padding: 0 !important; height: 600px !important; } </style><body>'));
    await page.goto(`file://${file}`);
    await page.evaluate(() => document.fonts.ready);
    const row = await page.locator('[data-msg-id="2"]').boundingBox();
    const [today, ours] = ['today', 'native'].map((whose) => join(out, `acting-${theme}-${name}-${whose}.png`));
    const height = Math.round(row.height) + 44;
    await page.screenshot({ path: today, clip: { x: 0, y: Math.round(row.y) - 40, width: 620, height } });
    await page.close();
    execFileSync('convert', [join(out, `acting-${theme}-${name}.png`), '-crop', `620x${height}+0+${Math.round(top) - 40}`, '+repage', ours]);
    const both = join(out, `acting-${theme}-${name}-both.png`);
    console.log(`${both}: ${sideBySide(ours, today, both).toFixed(1)}% differs`);
  };
  await does('write', ann, 'theirs');
  await texts('theirs is there', 'theirs');
  for (const text of ['first', 'second']) { await app.type(text); await app.key('Return'); }
  await until('both to have arrived', async () => (await says()).endsWith('second'));
  // The last message's a line of text above the composer.
  const [, box] = await app.place('message-box');
  const last = [300, box - 48];

  // Beside it.
  await app.move(last);
  await app.place('tools');
  await picture('tools');
  const bottom = async () => { const [, y, , height] = await app.place('tools'); return y + height; };
  await beside('tools', await bottom(), {});
  await app.move('pin');
  await wait(100);
  check(app.has('tools'), 'its buttons stay while the pointer is on them');
  await app.move([300, 60]);
  await app.gone('tools');
  await app.move(last);
  await app.click('pin');
  await until('it to be pinned', async () => (await theirs()).find((one) => one.plaintext === 'second').pinned_at);
  console.log('  ok   it is pinned');
  await app.shows('and everybody is told', ([, , now]) => now.length === 3);
  await wait(500);
  // Over the notice of that.
  const above = [300, box - 93];
  await app.move([300, 60]); await app.move(above);
  await picture('pinned');
  await app.click('pin');
  await until('it not to be', async () => !(await theirs()).find((one) => one.plaintext === 'second').pinned_at);
  console.log('  ok   and not any more');
  await app.move([300, 60]);
  await app.type('third');
  await app.key('Return');
  await until('it to have arrived', async () => (await says()).endsWith('third'));
  await app.move(last);

  await app.click('reply');
  await app.type('an answer');
  await app.key('Return');
  await until('the answer', async () => (await theirs()).at(-1).plaintext === 'an answer');
  check((await theirs()).at(-1).parent_message_id === (await theirs()).at(-2).id, 'it is answered');

  // Sent on: it waits in the composer of the chat that's picked.
  const forwards = async () => {
    await app.move([300, 60]); await app.move(last);
    await app.click('send-on');
    await app.place('search');
  };
  await forwards();
  await picture('forward');
  await app.type('nowhere');
  await picture('nowhere');
  for (let n = 0; n < 7; n += 1) await app.key('BackSpace');
  await app.type('BE');
  await app.key('Tab');
  await app.key('Return');
  await app.place('onward');
  await picture('onward');
  await app.click('stop-forwarding');
  await app.gone('onward');
  await forwards();
  await app.type('ben');
  await app.key('Tab');
  await app.key('Return');
  await app.place('onward');
  await app.click('message-box');
  await app.type('look');
  await app.key('Return');
  await until('both to have arrived', async () => (await theirs()).at(-1).plaintext === 'look');
  const at = (await theirs()).at(-3).timestamp;
  check((await theirs()).at(-2).plaintext === `fwd:v1:{"t":${at}}\nan answer`, 'it is sent on, before what is written with it');
  await picture('forwarded');
  // As it was before.
  for (let n = 0; n < 2; n += 1) { await does('read', ann); await app.move([300, 60]); await app.move(last); await app.click('delete', 1, 'shift'); await wait(500); }
  await until('both to be gone', async () => (await theirs()).at(-1).plaintext === 'an answer');

  // Edited in its place.
  await app.move([300, 60]); await app.move(last);
  await app.click('edit');
  await app.place('edit-box');
  await app.type(', edited');
  // While somebody types nothing's lit under the pointer.
  await app.move([302, box - 48]);
  await picture('editing');
  await beside('editing', await bottom(), { editingMessageId: 2 }, 'an answer, edited');
  await app.key('Escape');
  await app.gone('edit-box');
  await app.type('goes to the composer');
  await picture('left');
  for (let n = 0; n < 20; n += 1) await app.key('BackSpace');
  await app.move([300, 60]); await app.move(last);
  await app.click('edit');
  await app.place('edit-box');
  await app.type(', edited');
  await app.key('Return');
  await app.gone('edit-box');
  await until('it to be changed', async () => (await theirs()).at(-1).plaintext === 'an answer, edited');
  console.log('  ok   it is edited, and not when Escape was pressed');

  // Its menu.
  await app.click(last, 3);
  await app.place('menu');
  await picture('menu');
  await app.key('Escape');
  await app.gone('menu');
  const picks = async (at, times) => {
    await app.click(at, 3);
    await app.place('menu');
    // After the six emoji and Add Reaction.
    for (let n = 0; n < times + 7; n += 1) await app.key('Down');
    await app.key('Return');
    await app.gone('menu');
  };
  await picks(last, 5);
  const read = `import tkinter; it = tkinter.Tk(); it.withdraw(); print(it.selection_get(selection='CLIPBOARD', type='UTF8_STRING'), end='')`;
  const copied = await until('it to be copied', () => {
    try { return execFileSync('python3', ['-c', read], { env: { ...process.env, DISPLAY: app.display }, stdio: ['ignore', 'pipe', 'ignore'] }).toString(); } catch { return null; }
  });
  check(copied === 'an answer, edited', 'its text is copied');
  await picks(last, 6);
  await app.place('close-versions');
  await picture('versions');
  await app.click('close-versions');
  await app.gone('close-versions');

  // Deleted once that's confirmed; or at once, with Shift.
  await app.move([300, 60]); await app.move(last);
  await app.click('delete');
  await app.place('confirm');
  await picture('deleting');
  await app.click('cancel');
  await app.gone('confirm');
  check((await says()).endsWith('an answer, edited'), 'nothing is deleted yet');
  await app.move([300, 60]); await app.move(last);
  await app.click('delete');
  await app.place('confirm');
  await wait(300);
  await app.key('Return');
  await app.gone('confirm');
  await until('it to be deleted', async () => (await says()) === 'theirs,first,second,,third');
  console.log('  ok   it is deleted once that is confirmed');
  await app.move([300, 60]); await app.move(last);
  await app.click('delete', 1, 'shift');
  await until('it to be deleted', async () => (await says()) === 'theirs,first,second,');
  check(!app.has('confirm'), 'with Shift nobody is asked');

  // Out of reach.
  await app.click('message-box');
  await app.type('fourth');
  await app.key('Return');
  await until('it to have arrived', async () => (await says()).endsWith('fourth'));
  await app.move([300, 60]); await app.move(last);
  await app.click('edit');
  await app.type(' again');
  line.cut();
  await app.key('Return');
  await app.place('said');
  check(app.has('edit-box'), 'what could not be saved is still there to be');
  await picture('unsaved');
  console.log('all good');
} catch (error) {
  if (app) { await app.picture(join(out, 'acting-failed.png')).catch(() => {}); console.log(app.log().slice(-600)); }
  throw error;
} finally {
  await app?.close();
  await browser.close();
  await close();
  rmSync(folder, { recursive: true, force: true });
}
