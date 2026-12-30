// A right click in the native app's box: corrections, words taught to the spellchecker (which today's app has too), and the
// clipboard: node native/compare/correcting.mjs <folder for the pictures> [theme]
// (after: cargo build -p voicaw-app --features drive --example chat)
import { join } from 'node:path';
import { until } from './drive.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', theme = 'dark'] = process.argv.slice(2);
const { ann, does, today, line, open, close } = await pair(3364, ':122');
let app;
try {
  await does('write', ann, 'Hello');
  app = await open('one', theme, '', { SPELLING: '1' });
  await app.shows('the chat', ([, , texts]) => texts.length === 1);
  await wait(300);
  // Another device of hers.
  const { does: hers } = await today('ann');
  const all = async () => (await does('read', ann)).map((it) => it.plaintext);
  const picture = async (name) => { await wait(350); await app.picture(join(out, `correcting-${theme}-${name}.png`)); };
  // The word the box begins with.
  const rightClick = async () => {
    const [x, y, , height] = await app.place('message-box');
    await app.click([x + 25, y + height / 2], 3);
    await app.place('menu');
    await wait(200);
  };
  const pick = async (...keys) => {
    for (const key of keys) await app.key(key);
    await app.gone('menu');
    await wait(200);
  };
  let count = 1;
  const sent = async () => {
    await app.key('Return');
    count += 1;
    await until('it to arrive', async () => (await all()).length === count);
    return (await all()).at(-1);
  };
  const ups = (many) => Array(many).fill('Up');

  await app.click('message-box');
  await app.type('wrold peace ');
  await wait(500);
  await rightClick();
  await picture('wrong');
  await pick('Down', 'Return');
  check(await sent() === 'world peace', 'the first correction takes its place');

  // Undone in one step.
  await app.type('wrold peace ');
  await rightClick();
  await pick('Down', 'Return');
  await app.key('ctrl+z');
  // Spellcheck, Select All, Paste, Add to Dictionary: from the bottom.
  await rightClick();
  await pick(...ups(4), 'Return');
  await until("today's app to have it", async () => JSON.stringify(await hers('words')) === '["wrold"]');
  check(line.asked.some((one) => one.startsWith('PUT /api/dictionary')), 'a word is taught');
  await rightClick();
  await picture('taught');
  await app.key('Escape');
  await app.gone('menu');
  check(await sent() === 'wrold peace', "it's undone, and no correction is offered any more");

  // Today's app takes it back: it's wrong here again.
  await hers('words', ['Voicaw']);
  await wait(500);
  await app.type('wrold peace ');
  await rightClick();
  await pick('Down', 'Return');
  check(await sent() === 'world peace', "what today's app takes out is wrong here too");

  // All of it, cut, and pasted twice.
  await app.type('voicaw peace');
  await rightClick();
  await pick(...ups(2), 'Return');
  await rightClick();
  await picture('selected');
  await pick('Down', 'Return');
  for (const _ of [1, 2]) {
    await rightClick();
    await pick('Down', 'Return');
  }
  check((await sent()).replace('voicaw peace', '') === 'voicaw peace', 'cut, and pasted, the second time where it was clicked');

  // Not checked at all.
  await app.type('wrold peace ');
  await wait(500);
  await rightClick();
  await pick('Up', 'Return');
  await rightClick();
  await picture('off');
  // Paste comes first now.
  await pick('Down', 'Return');
  check((await sent()).includes('voicaw peace'), 'without spellcheck nothing is corrected');
  console.log('all good');
} catch (error) {
  await app?.picture(join(out, 'correcting-failed.png')).catch(() => {});
  console.log(app?.log().split('\n').slice(-5).join('\n').slice(-1500));
  throw error;
} finally {
  await app?.close();
  await close();
}
