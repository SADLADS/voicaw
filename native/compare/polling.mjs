// Voting in polls in the native app, with somebody in today's: node native/compare/polling.mjs <folder for the pictures> [theme]
// (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome } from '../../e2e/helpers.mjs';
import { sideBySide, until } from './drive.mjs';
import { page as html, todaysList, todaysVoters } from './message.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', theme = 'dark'] = process.argv.slice(2);
const { ann, does, line, open, close } = await pair(3416, ':121');
const browser = await launchChrome();
const folder = mkdtempSync(join(tmpdir(), 'voicaw-polling-'));
const written = (about) => `poll:v1:${JSON.stringify({ q: 'Lunch?', multi: false, open: true, r: 'rrrrrrr1', d: 86400, o: [{ id: 'aaaaaaa1', t: 'Pizza', e: '🍕' }, { id: 'aaaaaaa2', t: 'Soup' }], ...about })}`;
let app;
try {
  await does('write', ann, written());
  const all = async () => does('read', ann);
  const { id, sender_id: ben } = (await all()).at(-1);
  const votes = async (of = id) => (await all()).find((one) => one.id === of).reactions.map((one) => `${one.user_id === ann ? 'ann' : 'ben'} ${one.emoji.replace(/"i":"[a-z0-9]{8}"/, '"i":"?"')}`).sort().join(', ');
  const becomes = async (what, wanted, of) => {
    await until(what, async () => (await votes(of)) === wanted).catch(async () => { throw new Error(`Not so: ${what}. ${await votes(of)}`); });
    console.log(`  ok   ${what}`);
  };
  const cake = 'ben poll:+{"i":"?","r":"rrrrrrr1","t":"Cake"}';
  await does('react', ann, id, ben, 'poll:+{"i":"bbbbbbb1","r":"rrrrrrr1","t":"Cake"}');
  app = await open('one', theme);
  const picture = async (name) => { await wait(350); const path = join(out, `polling-${theme}-${name}.png`); await app.picture(path); return path; };
  const [, field] = await app.place('add-answer');
  // The last of them is the one above that.
  const answer = (fromEnd) => [300, field - 6 - 20 - 46 * fromEnd];
  const page = await browser.newPage({ viewport: { width: 620, height: 632 }, reducedMotion: 'reduce' });
  page.setDefaultTimeout(5000);
  const shows = async (inside, more = '') => {
    writeFileSync(join(folder, 'page.html'), html(theme, inside).replace('.dm-message-content { margin: 0; }', more).replace('<html ', '<html data-message-display="cozy" '));
    await page.goto(`file://${join(folder, 'page.html')}`);
    await page.evaluate(() => document.fonts.ready);
  };
  const beside = async (name, ours, crop) => {
    const [today, native, both] = ['today', 'native', 'both'].map((whose) => join(out, `polling-${theme}-${name}-${whose}.png`));
    const { x, y, width, height } = crop.today;
    await page.screenshot({ path: today, clip: { x, y, width, height } });
    execFileSync('convert', [ours, '-crop', `${width}x${height}+${crop.native[0]}+${crop.native[1]}`, '+repage', native]);
    const differs = sideBySide(native, today, both);
    console.log(`${both}: ${differs.toFixed(1)}% differs`);
  };

  // Beside today's, with somebody's answer and room for one.
  await app.move([300, 60]);
  const nothing = () => {};
  const at = (await all()).at(-1).timestamp;
  const [shown] = await todaysList([{ by: 2, name: 'ben', at, text: written(), reactions: [[2, 'poll:+{"i":"bbbbbbb1","r":"rrrrrrr1","t":"Cake"}']] }], null, {}, { reactionNames: { 1: 'ann', 2: 'ben' }, canReply: true, canAddReactions: true, onAddPollAnswer: nothing, onRemovePollAnswer: nothing });
  await shows(shown, '.message-scroller { height: 600px; } #at { padding: 0 !important; height: 600px !important; }');
  const [form, poll] = [await page.locator('.poll-add-answer').boundingBox(), await page.locator('.poll').boundingBox()];
  const lower = Math.round(field - form.y);
  await beside('card', await picture('card'), { today: { x: Math.round(poll.x) - 4, y: Math.round(poll.y), width: Math.round(poll.width) + 8, height: Math.round(poll.height) }, native: [Math.round(poll.x) - 4, Math.round(poll.y) + lower] });

  // Chosen, then voted for.
  await app.click(answer(1));
  await picture('chosen');
  check((await votes()) === cake, 'choosing one tells nobody');
  await app.click('vote');
  await becomes('a vote arrives', `ann poll:aaaaaaa2, ${cake}`);
  await does('react', ann, id, ben, 'poll:aaaaaaa2');
  await app.gone('add-answer');
  await picture('results');
  const [, foot] = await app.place('poll-remove');
  const result = [300, foot - 26 - 92];
  await app.click(result);
  const place = await app.place('dialog');
  await wait(400);
  const [left, top, wide, high] = await app.place('dialog');
  const voters = await todaysVoters(written(), [[1, 'poll:aaaaaaa1'], [2, 'poll:+{"i":"bbbbbbb1","r":"rrrrrrr1","t":"Cake"}'], [2, 'poll:aaaaaaa2'], [1, 'poll:aaaaaaa2']].map(([user_id, emoji], n) => ({ id: n, user_id, emoji, timestamp: 1 })), { 1: 'ann', 2: 'ben' }, (await votes()) && 'aaaaaaa1');
  await shows(voters);
  const dialog = await page.locator('.vc-dialog').boundingBox();
  check(Math.abs(dialog.width - wide - 2) < 1.5 && Math.abs(dialog.height - high - 2) < 2, `the window with who voted is as large as today's (${dialog.width} by ${dialog.height}, ours ${wide + 2} by ${high + 2}, ${place.length && 'there'})`);
  await beside('voters', await picture('voters'), { today: { x: Math.round(dialog.x), y: Math.round(dialog.y), width: Math.round(dialog.width), height: Math.round(dialog.height) }, native: [Math.round(left) - 1, Math.round(top) - 1] });
  await app.key('Escape');
  await app.gone('dialog');
  await app.click('poll-remove');
  await becomes('and is taken back', `${cake}, ben poll:aaaaaaa2`);
  await app.click('poll-show');
  await app.click('poll-back');

  // An answer of ours.
  await app.click('add-answer');
  await app.type('  Hot   tea ');
  await app.key('Return');
  const tea = 'ann poll:+{"i":"?","r":"rrrrrrr1","t":"Hot tea"}';
  await becomes('an answer is added, on one line', `${tea}, ${cake}, ben poll:aaaaaaa2`);
  await app.place('take-out');
  await app.click('add-answer');
  await app.type('hot TEA');
  await app.click('add-it');
  await app.place('trouble');
  await picture('twice');
  await app.click('add-answer');
  await app.key('BackSpace');
  await app.gone('trouble');
  check((await votes()) === `${tea}, ${cake}, ben poll:aaaaaaa2`, 'one that is there is not added');
  await app.click('take-out');
  await app.place('confirm');
  await picture('asks');
  await app.key('Return');
  await becomes('and ours is removed, once that is confirmed', `${cake}, ben poll:aaaaaaa2`);
  await app.gone('dialog');

  // Out of reach: what's chosen stays.
  line.cut();
  await wait(300);
  await app.click(answer(1));
  await app.click('vote');
  await app.place('toast');
  await picture('failed');
  line.isGone = false;
  await until('it to be saved', async () => { await app.click('vote'); await wait(700); return (await votes()).startsWith('ann poll:aaaaaaa2'); }, 20000);
  console.log('  ok   a vote that could not be saved can be tried again');

  // One of ours, where somebody else added an answer.
  await app.click('message-box');
  await app.type(written({ q: 'Mine', o: [{ id: 'aaaaaaa1', t: 'Yes' }] }));
  await app.key('Return');
  await until('ours to have arrived', async () => (await all()).length === 2);
  const mine = (await all()).at(-1).id;
  check((await all()).at(-1).plaintext === written({ q: 'Mine', o: [{ id: 'aaaaaaa1', t: 'Yes' }] }), 'it is what was written');
  await does('react', ann, mine, ann, 'poll:+{"i":"ccccccc1","r":"rrrrrrr1","t":"No"}');
  await does('react', ann, mine, ann, 'poll:+{"i":"ccccccc2","r":"rrrrrrr1","t":"Perhaps"}');
  await does('react', ann, mine, ann, 'poll:ccccccc1');
  await wait(600);
  await app.click('take-out');
  await app.click('confirm');
  const others = 'ben poll:+{"i":"?","r":"rrrrrrr1","t":"No"}, ben poll:+{"i":"?","r":"rrrrrrr1","t":"Perhaps"}, ben poll:ccccccc1';
  await becomes('somebody else\'s answer is removed from ours', `ann poll:-ccccccc2, ${others}`, mine);
  await app.gone('dialog');
  // Only a third person's vote would keep it (vectors/polling.mjs).
  await app.place('take-out');
  console.log('  ok   and one that only who added it chose can be too');
  await picture('ours');
  await app.click('poll-end');
  await app.click('confirm');
  await until('it to have ended', async () => { const now = await all(); return now.at(-1).system === 'poll_end' && now.at(-1).parent_message_id === mine && /"x":\d+/.test(now.at(-2).plaintext); });
  await app.gone('poll-end');
  await picture('ended');
  console.log('  ok   it is ended, for everybody');
  console.log('all good');
} catch (error) {
  await app?.picture(join(out, 'polling-failed.png')).catch(() => {});
  console.log(app?.log().split('\n').slice(-5).join('\n'));
  throw error;
} finally {
  await app?.close();
  await browser.close();
  await close();
  rmSync(folder, { recursive: true, force: true });
}
