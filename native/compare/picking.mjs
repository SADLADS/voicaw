// Picking emoji in the native app, beside today's picker: node native/compare/picking.mjs <folder for the pictures> [theme]
// (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome } from '../../e2e/helpers.mjs';
import { BARS, sideBySide, until } from './drive.mjs';
import { page as html, todaysPicker } from './message.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', theme = 'dark'] = process.argv.slice(2);
const [WIDTH, HEIGHT] = [400, 400];
const searched = 'cat';
const shown = { all: await todaysPicker(), found: await todaysPicker(searched) };
const { ann, does, open, close } = await pair(3370, ':118');
const browser = await launchChrome(BARS);
const folder = mkdtempSync(join(tmpdir(), 'voicaw-picking-'));
let app;
try {
  await does('write', ann, 'theirs');
  const last = async () => (await does('read', ann)).at(-1);
  const reactions = async () => (await last()).reactions.map((one) => `${one.user_id === ann ? 'ann' : 'ben'} ${one.emoji}`).sort().join(', ');
  const becomes = async (what, of, wanted) => { await until(`${what}: ${wanted}`, async () => (await of()) === wanted); console.log(`  ok   ${what}`); };
  app = await open('one', theme);
  const picture = async (name) => { await wait(350); const at = join(out, `picking-${theme}-${name}.png`); await app.picture(at); return at; };
  await app.shows('the message', ([, , now]) => now.length === 1);
  const [, box] = await app.place('message-box');

  // Beside today's.
  const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT }, reducedMotion: 'reduce' });
  const beside = async (name) => {
    const [x, y, width, height] = await app.place('emoji-picker');
    const whole = await picture(name);
    writeFileSync(join(folder, 'page.html'), html(theme, shown[name]).replace('</style><body>', ` #at { padding: 0 !important; height: ${HEIGHT}px !important; } .emoji-picker { right: 10px !important; bottom: 10px !important; max-height: none !important; height: ${height + 2}px !important; } </style><body>`));
    await page.goto(`file://${join(folder, 'page.html')}`);
    await page.evaluate((words) => { const it = document.querySelector('.emoji-picker-search'); it.value = words; it.focus(); return Promise.all([document.fonts.ready, new Promise((done) => { setTimeout(done, 1200); })]); }, name === 'found' ? searched : '');
    const [today, ours, both] = ['today', 'native', 'both'].map((whose) => join(out, `picking-${theme}-${name}-${whose}.png`));
    await page.screenshot({ path: today });
    execFileSync('convert', [whole, '-crop', `${WIDTH}x${HEIGHT}+${Math.round(x + width + 11 - WIDTH)}+${Math.round(y + height + 11 - HEIGHT)}`, '+repage', ours]);
    console.log(`${both}: ${sideBySide(ours, today, both).toFixed(1)}% differs`);
  };
  await app.click('emoji');
  await app.move([100, 60]);
  await beside('all');
  await app.type(searched);
  await wait(300);
  await beside('found');
  await app.click('clear-search');
  await app.place('last-kind');
  await app.type(searched);

  // Enter picks the first, and what's written goes on after it.
  await app.key('Return');
  await app.gone('emoji-picker');
  await app.type(' is a cat');
  await app.key('Return');
  await becomes('the first that was found is written', async () => (await last()).plaintext, '🐱 is a cat');

  // One with Shift held, and one without; in another skin.
  await app.click('emoji');
  await app.click('tone');
  await app.place('last-tone');
  await picture('tones');
  await app.click('last-tone');
  await app.type('wave');
  await app.click('first-emoji', 1, 'shift');
  check(app.has('emoji-picker'), 'with Shift held it stays');
  await app.click('first-emoji');
  await app.gone('emoji-picker');
  await app.key('Return');
  await becomes('both are written, in the skin that was picked', async () => (await last()).plaintext, '👋🏿👋🏿');

  // By the keyboard alone, down to the flags and back out.
  await app.click('emoji');
  await app.click('last-kind');
  await wait(200);
  await app.move('emoji-grid');
  await picture('flags');
  await app.key('Tab');
  await app.key('End');
  await picture('keyboard');
  await app.key('Return');
  await app.gone('emoji-picker');
  await app.key('Return');
  await becomes('the last one of all', async () => (await last()).plaintext, '🏳️');
  await app.click('emoji');
  await app.place('emoji-picker');
  await app.click('emoji');
  await app.gone('emoji-picker');
  await app.click('emoji');
  await app.click([100, 60]);
  await app.gone('emoji-picker');
  await app.click('emoji');
  await app.key('Escape');
  await app.gone('emoji-picker');
  console.log('  ok   its button, elsewhere and Escape close it');

  // For a message, by its button.
  await does('write', ann, 'and this');
  await wait(500);
  const [, y] = await app.place('message-box');
  await app.move([300, y - 50]);
  await app.click('add-reaction');
  await app.place('emoji-picker');
  await picture('for-one');
  await app.type('tada');
  await app.key('Return');
  await app.gone('emoji-picker');
  await becomes('a reaction', reactions, 'ann 🎉');
  // The + beside it.
  await app.click('another');
  await app.type('tada');
  await app.key('Return');
  await app.gone('emoji-picker');
  const [plus] = await app.place('another');
  await app.click('another');
  await app.type('eyes');
  await app.key('Return');
  await becomes('the same again stays, and another comes with it', reactions, 'ann 🎉, ann 👀');
  // It's further on once the other is shown.
  await until('both to be shown', async () => (await app.place('another'))[0] > plus);
  await app.click('another');
  await app.place('emoji-picker');
  await app.click('another');
  await app.gone('emoji-picker');
  // From the menu, after the six.
  await app.move([300, box - 60]);
  await app.click([300, y - 60], 3);
  await app.place('menu');
  for (let n = 0; n < 7; n += 1) await app.key('Down');
  await app.key('Return');
  await app.gone('menu');
  await app.place('emoji-picker');
  await app.type('fire');
  await app.key('Return');
  await becomes('from the menu', reactions, 'ann 🎉, ann 👀, ann 🔥');
  await app.key('Escape');
  await app.click('emoji');
  await picture('used');
  console.log('all good');
} catch (error) {
  await app?.picture(join(out, 'picking-failed.png'));
  console.log(app?.log().split('\n').slice(-5).join('\n'));
  throw error;
} finally {
  await app?.close();
  await browser.close();
  await close();
  rmSync(folder, { recursive: true, force: true });
}
