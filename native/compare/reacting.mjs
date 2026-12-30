// Reacting to messages in the native app, with somebody in today's: node native/compare/reacting.mjs <folder for the pictures> [theme]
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
const { ann, does, line, open, close } = await pair(3373, ':117');
const browser = await launchChrome();
const folder = mkdtempSync(join(tmpdir(), 'voicaw-reacting-'));
let app;
try {
  await does('write', ann, 'theirs');
  const { id, sender_id: ben } = (await does('read', ann)).at(-1);
  const all = async () => (await does('read', ann)).at(-1).reactions.map((one) => `${one.user_id === ann ? 'ann' : 'ben'} ${one.emoji}`).sort().join(', ');
  const becomes = async (what, wanted) => { await until(`${what}: ${wanted}`, async () => (await all()) === wanted); console.log(`  ok   ${what}`); };
  app = await open('one', theme);
  const picture = async (name) => { await wait(350); await app.picture(join(out, `reacting-${theme}-${name}.png`)); };
  await app.shows('the message', ([, , now]) => now.length === 1);
  const [, box] = await app.place('message-box');
  const away = [300, 60];

  // Theirs, and the same one.
  await does('react', ann, id, ben, '🎉');
  await app.place('reaction');
  await becomes('theirs is there', 'ben 🎉');
  await app.click('reaction');
  await becomes('pressed, it is ours too', 'ann 🎉, ben 🎉');
  await does('react', ann, id, ben, '👀');
  await wait(400);
  await app.move(away);
  await picture('chips');
  // Inside its border.
  const [x, y, , height] = (await app.place('reaction')).map((it, at) => it + (at < 2 ? -1 : 2));
  check(Math.abs(height - 26) < 0.5, 'a chip is as high as today');

  // Beside today's: the message with the pointer on it, and what's offered first.
  const on = [300, y - 14];
  await app.move(on);
  await app.place('quick');
  await picture('beside');
  const at = (await does('read', ann)).at(-1).timestamp;
  const [shown] = await todaysList([{ by: 2, name: 'ben', at, text: 'theirs', reactions: [[2, '🎉'], [1, '🎉'], [2, '👀']] }], null, {}, { reactionNames: { 1: 'ann', 2: 'ben' }, hoveredMsgId: 1, canPin: true, canReply: true, canAddReactions: true, onTogglePin: () => {}, onForward: () => {} });
  const page = await browser.newPage({ viewport: { width: 620, height: 600 }, reducedMotion: 'reduce' });
  writeFileSync(join(folder, 'page.html'), html(theme, shown).replace('.dm-message-content { margin: 0; }', '').replace('<html ', '<html data-message-display="cozy" ').replace('</style><body>', ' .message-scroller { height: 600px; } #at { padding: 0 !important; height: 600px !important; } </style><body>'));
  await page.goto(`file://${join(folder, 'page.html')}`);
  await page.evaluate(() => document.fonts.ready);
  const row = await page.locator('[data-msg-id="1"]').boundingBox();
  await page.mouse.move(300, row.y + 20);
  const [today, ours, both] = ['today', 'native', 'both'].map((whose) => join(out, `reacting-${theme}-beside-${whose}.png`));
  const tall = Math.round(row.height) + 44;
  await page.screenshot({ path: today, clip: { x: 0, y: Math.round(row.y) - 40, width: 620, height: tall } });
  const chip = await page.locator('.reaction-chip').nth(1).boundingBox();
  check(Math.abs(chip.width - (await app.place('reaction'))[2] - 2) <= 1.5, 'and as wide');
  execFileSync('convert', [join(out, `reacting-${theme}-beside.png`), '-crop', `620x${tall}+0+${Math.round(y - (chip.y - row.y)) - 40}`, '+repage', ours]);
  console.log(`${both}: ${sideBySide(ours, today, both).toFixed(1)}% differs`);

  // One of those offered: the third is ❤️, after 🎉, which was used, and 👍.
  await app.click('quick');
  await becomes('one that is offered', 'ann ❤️, ann 🎉, ben 🎉, ben 👀');
  await app.click('reaction');
  await becomes('and not any more', 'ann 🎉, ben 🎉, ben 👀');

  // Who it was, under the pointer; and all of them.
  const first = [x - 40, y + 13];
  await app.move(first);
  await app.place('reaction-card');
  await picture('card');
  await app.move('reaction-card');
  await wait(400);
  check(app.has('reaction-card'), 'the card stays while the pointer is on it');
  await app.move(away);
  await app.gone('reaction-card');
  await app.move(first);
  await app.click('reaction-card');
  await app.place('take-back');
  await picture('all');
  await app.click('take-back');
  await becomes('taken back in the window with all of them', 'ben 🎉, ben 👀');
  await app.gone('take-back');
  await app.click('tab');
  await picture('second');
  await app.key('Escape');
  await app.gone('tab');

  // In the menu: those come first for the keyboard, too.
  await app.click(on, 3);
  await app.place('menu');
  await picture('menu');
  for (let n = 0; n < 3; n += 1) await app.key('Down');
  await app.key('Return');
  await app.gone('menu');
  await becomes('picked in the menu', 'ann 👍, ben 🎉, ben 👀');

  // It can't be said to the server.
  line.cut();
  await wait(300);
  await app.click(first);
  await app.place('toast');
  await picture('failed');
  console.log('all good');
} catch (error) {
  await app?.picture(join(out, 'reacting-failed.png'));
  console.log(app?.log().split('\n').slice(-5).join('\n'));
  throw error;
} finally {
  await app?.close();
  await browser.close();
  await close();
  rmSync(folder, { recursive: true, force: true });
}
