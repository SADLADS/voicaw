// Writing in the native app to somebody in today's, on a throwaway server that can be out of reach:
// node native/compare/writing.mjs <folder for the pictures>    (after: cargo build -p voicaw-app --features drive --example chat)
import { join } from 'node:path';
import { check, pair, wait } from './pair.mjs';
import { until } from './drive.mjs';

const out = process.argv[2] ?? '.';
const { ann, does, line, open, close } = await pair(3394, ':114');
const is = (texts, unsent) => ([, , ...all]) => JSON.stringify(all) === JSON.stringify([texts, unsent]);
const theirs = async () => (await does('read', ann)).map((one) => one.plaintext).join();
let app;
try {
  app = await open('one');
  // The keyboard's in the box as the chat's opened.
  await app.type('mine 1');
  await app.key('Return');
  await app.shows('what is written is there', is(['mine 1'], []));
  await until('it to have arrived', async () => await theirs() === 'mine 1');

  line.cut();
  await app.type('mine 2');
  await app.click('send');
  await app.shows('out of reach, it could not be sent', is(['mine 1'], ['mine 2']));
  await app.type('  mine 3');
  await app.key('Return');
  await app.shows('nor could another', is(['mine 1'], ['mine 2', 'mine 3']));
  await wait(300);
  await app.picture(join(out, 'writing-unsent.png'));
  // Of the lower one: both have one.
  await app.click('retry');
  await until('all three to be told of', () => app.log().split('not sent\n').length === 4);
  await app.shows('sent again it still cannot be', is(['mine 1'], ['mine 2', 'mine 3']));

  line.isGone = false;
  await does('write', ann, 'back');
  await app.shows('within reach again, what was missed comes above them', is(['mine 1', 'back'], ['mine 2', 'mine 3']));
  await app.click('discard');
  await app.shows('one is given up', is(['mine 1', 'back'], ['mine 2']));
  await app.click('retry');
  await app.shows('the other is sent', is(['mine 1', 'back', 'mine 2'], []));
  await until('it to have arrived', async () => (await theirs()).endsWith(',mine 2'));
  check(await theirs() === 'mine 1,back,mine 2', 'each arrived once, and never what was given up');

  // An answer, but not once Escape was pressed. (The button that had the keyboard is gone.)
  await app.click('message-box');
  const answers = async () => (await does('read', ann)).map((one) => one.parent_message_id);
  await app.key('F3');
  await app.type('no answer');
  await app.key('Escape');
  await app.key('Return');
  await app.shows('something else is sent', is(['mine 1', 'back', 'mine 2', 'no answer'], []));
  // One that's still on its way can't be answered.
  await until('it to have arrived', async () => (await answers()).length === 4);
  await wait(300);
  await app.key('F3');
  await app.type('an answer');
  await wait(300);
  await app.picture(join(out, 'writing-answer.png'));
  await app.key('Return');
  await until('both to have arrived', async () => (await answers()).length === 5);
  const all = await answers();
  check(!all[3] && all[4] === (await does('read', ann))[3].id, 'what is answered is, unless Escape was pressed');
  await app.key('Return');
  await app.type('   ');
  await app.key('Return');
  await wait(300);
  check((await answers()).length === 5, 'nothing is sent of nothing');

  await app.type('not done');
  await wait(300);
  await app.key('F6');
  await wait(500);
  await app.type(' yet');
  await app.key('Return');
  await until('it to have arrived', async () => (await theirs()).endsWith(',not done yet'));
  console.log('  ok   what was typed is there again when the chat is, with the keyboard in it');

  await does('typing', ann);
  await until('who is typing', () => app.has('typing'));
  await does('write', ann, 'typed');
  await until('it to be over', () => !app.has('typing'));
  console.log('  ok   somebody who types is shown, until it is here');
} finally {
  await app?.close();
  await close();
}
console.log('all good');
