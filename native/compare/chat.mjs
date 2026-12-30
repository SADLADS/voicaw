// A chat that's open in the native app, with today's app at the other end, on a throwaway server that can be out of reach:
// node native/compare/chat.mjs <folder for the pictures>    (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
import { check, pair, wait } from './pair.mjs';
import { until } from './drive.mjs';

const out = process.argv[2] ?? '.';
const { ann, does, line: between, open, close } = await pair(3391, ':104');
let app;
const start = async (kept) => { app = await open(kept); return app; };
const shows = (what, is) => app.shows(what, is);
const [states, now] = [() => app.states(), () => app.now()];
const last = (...texts) => ([, , all]) => JSON.stringify(all.slice(-texts.length)) === JSON.stringify(texts);
try {
  app = await start('one');
  await wait(700);
  await app.picture(join(out, 'chat-empty.png'));
  const first = await does('write', ann, 'the first one');
  await shows('the first message of a chat comes in', last('the first one'));
  await wait(900); // It's kept once the chat's rested.
  await app.close();

  const second = await does('write', ann, 'number 1');
  for (let n = 2; n < 130; n += 1) await does('write', ann, `number ${n}`);
  app = await start('one');
  await shows('the newest ones, and there are more', ([kept, more, all]) => !kept && more && all.length === 50 && all[49] === 'number 129');
  check(JSON.stringify(states()[0]) === JSON.stringify([true, false, ['the first one'], []]), 'what was kept was shown before that');
  const middle = [300, 300];
  for (let n = 0; n < 40 && now()[2].length < 130; n += 1) { await app.wheel(middle, -10); await wait(60); }
  await shows('going up, all of it', ([, more, all]) => !more && all.length === 130 && all[0] === 'the first one');
  await does('edit', ann, first, 'the first one, edited');
  await shows('one is edited', ([, , all]) => all[0] === 'the first one, edited');
  const gone = await does('write', ann, 'not for long');
  await does('delete', gone);
  await does('write', ann, 'number 130');
  await shows('one is deleted, and one comes', last('number 129', 'number 130'));

  between.cut();
  await does('write', ann, 'number 131');
  await does('delete', first);
  await wait(500);
  check(last('number 130')(now()), 'out of reach, it stays as it is');
  between.isGone = false;
  await shows('back, what was missed comes', last('number 130', 'number 131'));
  await wait(900);
  await app.close();

  between.cut();
  app = await start('one');
  await shows('out of reach, what is kept', ([kept, more, all]) => kept && more && all.length === 50 && all[49] === 'number 131');
  for (let n = 0; n < 40 && now()[2].length < 130; n += 1) { await app.wheel(middle, -10); await wait(60); }
  await shows('and all of it going up', ([kept, more, all]) => kept && !more && all.length >= 130);
  await app.wheel(middle, 5);
  await wait(500);
  await app.move([615, 622]);
  await app.picture(join(out, 'chat-before.png'));
  await does('write', ann, 'number 132');
  between.isGone = false;
  await shows('within reach again, it is as the server has it', ([kept, , all]) => !kept && all.at(-1) === 'number 132' && all[0] !== 'the first one, edited');
  await wait(300);
  await app.picture(join(out, 'chat-after.png'));
  const differs = execFileSync('sh', ['-c', 'compare -metric AE -extract 600x500+0+32 "$1" "$2" null: 2>&1 || true', 'sh', join(out, 'chat-before.png'), join(out, 'chat-after.png')]).toString();
  check(Number.parseFloat(differs) === 0, 'and what is being read has not moved');
  await app.close();

  between.cut();
  app = await start('two');
  await wait(1200);
  await app.picture(join(out, 'chat-not-kept.png'));
  check(!states().some(([, , all]) => all.length), 'out of reach and never opened here, nothing is shown');
  between.isGone = false;
  await shows('and once it can be, it is', ([kept, , all]) => !kept && all.at(-1) === 'number 132');
  await app.close();

  between.slow = 700;
  app = await start('one');
  await shows('with a slow server', ([kept, , all]) => !kept && all.length >= 50);
  check(states()[0][0] && states()[0][2].at(-1) === 'number 132', 'what is kept is shown meanwhile');
  await until('it to be read', () => app.log().includes('read\n'));
  check(!app.has('new'), 'nothing is new when all of it was read');
  between.slow = 0;
  await app.close();

  await does('write', ann, 'an answer', second);
  await does('write', ann, 'and more');
  app = await start('one');
  await until('the line where what is new starts', () => app.has('new'));
  const [[, line], [, answered]] = [await app.place('new'), await app.place('answered')];
  check(line < answered && answered - line < 40, 'what is new starts at the answer');
  await app.picture(join(out, 'chat-new.png'));
  await app.click('answered');
  await shows('clicking what it answers loads all up to there', ([, , all]) => all.includes('number 1'));
  await until('the answer to be out of sight', () => !app.has('answered'));
  await app.picture(join(out, 'chat-found.png'));
  await app.key('End');
  const short = await does('write', ann, 'soon gone');
  await does('write', ann, 'to nothing', short);
  await does('delete', short);
  await shows('one to a message that goes', last('and more', 'to nothing'));
  // It was on its way to the end when more came: it goes on to the new one, all of it in sight.
  let still = 0;
  await until('the end', async () => {
    const before = still;
    still = app.has('answered') ? (await app.place('answered'))[1] : 0;
    return still > 0 && still === before && still < 492;
  });
  console.log('  ok   on the way to the end, it goes on to what came meanwhile');
  // Twice in the same place may be between two steps of its way.
  await wait(400);
  await app.click([300, (await app.place('answered'))[1] + 10]);
  await app.picture(join(out, 'chat-gone.png'));
  await until('being told it is not there', () => app.log().includes('not found\n'));
  console.log('  ok   one that is gone is said not to be there');
} finally {
  await app?.close();
  await close();
}
console.log('all good');
