// What the native app offers while somebody types, beside today's: node native/compare/suggesting.mjs <folder for the pictures> [theme]
// (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, until } from './drive.mjs';
import { page as html, todaysComposer, todaysSuggestions } from './message.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', theme = 'dark'] = process.argv.slice(2);
const [WIDTH, HEIGHT] = [620, 420];
// Several themes can be tried at the same time.
const own = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'].indexOf(theme);
const { ann, does, open, close } = await pair(3420 + 3 * own, `:${120 + own}`);
const browser = await launchChrome(BARS);
const folder = mkdtempSync(join(tmpdir(), 'voicaw-suggesting-'));
let app;
try {
  await does('write', ann, 'theirs');
  const ben = (await does('read', ann)).at(-1).sender_id;
  const last = async () => (await does('read', ann)).at(-1).plaintext;
  const sends = async (what, wanted) => {
    await app.key('Return');
    await until(`${what}: ${wanted}`, async () => { const now = await last(); return typeof wanted === 'string' ? now === wanted : wanted.test(now); });
    console.log(`  ok   ${what}`);
  };
  const states = [['emoji', ':smi', ':smi'], ['mention', 'ti', '@ti'], ['time', '', '@time'], ['time', 'tomorrow 8pm', '@time tomorrow 8pm'], ['time', 'banana', '@time banana']];
  const people = [{ id: ben, username: 'ben', display_name: 'Timothy' }, { id: ann, username: 'ann' }];
  const composers = await todaysComposer(states.map(([, , typed]) => ({ typed })));
  const lists = await todaysSuggestions(people, states);
  app = await open('one', theme, 'yes');
  await app.shows('the message', ([, , now]) => now.length === 1);
  const empties = async (length) => { for (let n = 0; n < length; n += 1) await app.key('BackSpace'); await app.gone('suggestions'); };

  // Beside today's.
  const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT }, reducedMotion: 'reduce' });
  for (const [index, [, , typed]] of states.entries()) {
    const [whole, today, ours, both] = ['whole', 'today', 'native', 'both'].map((whose) => join(out, `suggesting-${theme}-${index}-${whose}.png`));
    await app.type(typed);
    await app.place('suggestions');
    await app.move([300, 60]);
    await wait(300);
    await app.picture(whole);
    const file = join(folder, 'page.html');
    const shown = composers[index].replace(/<div class="[^"]*dm-chat-wrapper[^>]*>/, (it) => it + lists[index]);
    writeFileSync(file, html(theme, shown).replace('</style><body>', ` :root { --vc-app-height: 600px !important; } #at { padding: 0 !important; height: ${HEIGHT}px !important; } .vc-column { height: 100%; display: flex; flex-direction: column; } </style><body>`));
    await page.goto(`file://${file}`);
    await page.evaluate(() => { document.querySelector('#dm-input').focus(); return document.fonts.ready; });
    await page.screenshot({ path: today });
    execFileSync('convert', [whole, '-crop', `${WIDTH}x${HEIGHT}+0+${632 - HEIGHT}`, '+repage', ours]);
    console.log(`${both}: ${sideBySide(ours, today, both).toFixed(1)}% differs`);
    await empties(typed.length);
  }

  // By the keyboard: down past the end is the first again, up from it the last.
  await app.type('a :smi');
  await app.place('suggestions');
  for (let n = 0; n < 8; n += 1) await app.key('Down');
  await app.key('Return');
  await app.gone('suggestions');
  await app.type('b :smi');
  await app.place('suggestions');
  await app.key('Down');
  await app.key('Up');
  await app.key('Tab');
  await app.gone('suggestions');
  await sends('the first, by going around, and by Tab', /^a (\S+) b \1$/u);
  // A name in full, and undone.
  await app.type('so :fire:');
  await sends('a name in full is its emoji', 'so 🔥');
  await app.type(':fire:');
  await app.key('ctrl+z');
  await sends('undone it stays a name', ':fire:');
  // Not wanted, until something else is typed; Return sends.
  await app.type(':smi');
  await app.place('suggestions');
  await app.key('Escape');
  await app.gone('suggestions');
  await app.type('l');
  await app.place('suggestions');
  await app.key('Escape');
  await app.gone('suggestions');
  await sends('Escape closes them', ':smil');

  await app.type('@');
  await app.click('second-suggestion');
  await app.gone('suggestions');
  await app.type('and you');
  await sends('somebody, with the mouse', `<@${ben}> and you`);
  await app.type('@ti');
  await app.key('Up');
  await app.key('Return');
  await app.type('in 2 hours');
  await app.key('Down');
  await app.key('Down');
  await app.key('Return');
  await app.gone('suggestions');
  const before = Math.floor(Date.now() / 1000) + 7200;
  await sends('"@ti" leads to a time', /^<t:\d+:R>$/);
  const at = Number((await last()).match(/\d+/)[0]);
  check(Math.abs(at - before) < 10, 'which is in two hours');
  await app.type('@time banana');
  await app.place('suggestions');
  await sends('what is no time is sent as it is', '@time banana');

  // In a message that's edited.
  await app.type('the last');
  await sends('one more', 'the last');
  const [, y] = await app.place('message-box');
  await app.move([300, 60]); await app.move([300, y - 48]);
  await app.click('edit');
  await app.place('edit-box');
  await app.type(' :smi');
  await app.place('suggestions');
  await wait(300);
  await app.picture(join(out, `suggesting-${theme}-edit.png`));
  await app.key('Escape');
  await app.gone('suggestions');
  check(app.has('edit-box'), 'Escape only closes the list');
  await app.type('l');
  await app.key('Return');
  await app.gone('suggestions');
  await sends('and in a message that is edited', /^the last \p{Emoji}/u);
  console.log('all good');
} catch (error) {
  await app?.picture(join(out, 'suggesting-failed.png'));
  console.log(app?.log().split('\n').slice(-5).join('\n'));
  throw error;
} finally {
  await app?.close();
  await browser.close();
  await close();
  rmSync(folder, { recursive: true, force: true });
}
