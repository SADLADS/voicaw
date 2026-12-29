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
  await app.key('F2');
  await app.shows('what is written is there', is(['mine 1'], []));
  await until('it to have arrived', async () => await theirs() === 'mine 1');

  line.cut();
  await app.key('F2');
  await app.shows('out of reach, it could not be sent', is(['mine 1'], ['mine 2']));
  await app.key('F2');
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
  check(await theirs() === 'mine 1,back,mine 2', 'each arrived once, and never what was given up');
} finally {
  await app?.close();
  await close();
}
console.log('all good');
