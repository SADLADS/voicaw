// Where the app starts, where the bird leads back to, and a chat that's gone, with the real program against today's server.
// Needs cargo build -p voicaw-app --features drive --bins
//   node compare/starting.mjs <folder for pictures>
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { mkdirSync, mkdtempSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-starting-'));
mkdirSync(out, { recursive: true });
const ok = (what) => console.log(`  ok   ${what}`);
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');

async function newGroup(page, name, others) {
  await page.goto(`${WEB}/dm/friends`);
  await page.click('button[aria-label="New group"]');
  await page.fill('input[aria-label="Group name"]', name);
  for (const other of others) await page.check(`.user-picker-row:has-text("${other.name}") input`);
  await page.click('button:has-text("Create Group")');
  await page.waitForURL('**/dm/g/**');
  await page.waitForSelector('#dm-input');
  return page.url().split('/').pop();
}

/** Somebody's group loses somebody. */
async function removes({ page }, group, one) {
  await page.goto(`${WEB}/dm/g/${group}`);
  const button = `button[aria-label="Remove ${one.name}"]`;
  await page.waitForSelector('#dm-input');
  if (!await page.locator(button).count()) await page.click('.group-members-button');
  await page.click(button);
  await page.click('.confirm-dialog button:has-text("Remove"), [role="dialog"] button:has-text("Remove")');
  await page.waitForSelector(button, { state: 'detached' });
}

try {
  const [ann, ben, cat, dan] = await Promise.all(['ann', 'ben', 'cat', 'dan'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben, cat);
  const groups = {};
  for (const name of ['Climbers', 'Divers', 'Swimmers']) groups[name] = await newGroup(ben.page, name, [ann, cat]);
  for (const [one, text] of [[ben, 'First'], [cat, 'Then me']]) {
    await openChat(one.page, ann.id);
    await send(one.page, text);
  }
  await ann.page.goto(`${WEB}/privacy`);

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96' }, async (first, { between, mine, start }) => {
    let app = first;
    const row = (one) => `row ${one.name ?? one}`;
    // What the server's told is open.
    const is = (what, chat) => until(what, () => between.told.presence?.visible && between.told.presence.chatId === chat);
    const starts = async () => { between.told.presence = null; app = await start(); };
    const logsIn = async ({ name, password }) => {
      await app.click('name');
      await app.type(name);
      await app.click('password');
      await app.type(password);
      await app.key('Return');
    };
    // Until every chat's there, they move.
    const all = async () => { await app.place(row('Swimmers')); await rest(700); };

    await logsIn(ann);
    await is("cat's chat, the latest", String(cat.id));
    await app.place('message-box');
    ok('at first the latest conversation');

    await all();
    await app.click(row(ben));
    await is("ben's chat", String(ben.id));
    await app.click('row Friends');
    await app.place('tab-online');
    await app.click('settings');
    await app.gone('list');
    await rest(300);
    await starts();
    await is("ben's chat", String(ben.id));
    await app.place('message-box');
    await rest(300);
    await app.type('Straight on');
    await app.key('Return');
    await openChat(ben.page, ann.id);
    await ben.page.waitForSelector('.message-scroller :text("Straight on")');
    ok('then the last chat, not the pages after it, and it can be written in at once');

    await app.click('row Friends');
    await app.place('tab-online');
    await app.click('settings');
    await app.gone('list');
    await app.click('bird');
    await app.place('tab-online');
    ok('the bird leads back to the last page there, Friends as well');

    await all();
    await app.click(row('Climbers'));
    await is('the group', `group-${groups.Climbers}`);
    await starts();
    await is('the group again', `group-${groups.Climbers}`);
    await app.place('message-box');
    ok('a group');
    await app.close();
    await removes(ben, groups.Climbers, ann);
    await starts();
    await is("ben's chat, the latest", String(ben.id));
    await app.gone(row('Climbers'));
    await app.place('message-box');
    ok("one that's gone since: the latest conversation instead");

    await all();
    await app.click(row('Divers'));
    await is('the next group', `group-${groups.Divers}`);
    await app.place('message-box');
    await removes(ben, groups.Divers, ann);
    await is("ben's chat", String(ben.id));
    await app.gone(row('Divers'));
    ok('gone while it is open: the same');

    await app.click(row('Swimmers'));
    await is('the last group', `group-${groups.Swimmers}`);
    await app.click('settings');
    await app.gone('list');
    await removes(ben, groups.Swimmers, ann);
    await rest(500);
    await app.click('bird');
    await is("ben's chat", String(ben.id));
    ok('and gone while another page is open, the bird does not lead there');

    await app.click(row(cat));
    await is("cat's chat", String(cat.id));
    await rest(500);
    await app.close();
    await between.close();
    await starts();
    await app.place('chat-header');
    await app.place('strip');
    await rest(500);
    await app.picture(join(out, 'without.png'), { moves: true });
    await between.open();
    await is("cat's chat", String(cat.id));
    ok('without the server too');

    const kept = () => readdirSync(join(mine.home, 'voicaw'), { recursive: true }).filter((name) => /(^|\/)last-/.test(name));
    if (kept().length !== 1) throw new Error(`Not so: where they were is kept in ${kept().length} files`);
    await app.click('me');
    await app.click('log-out');
    await app.place('log-in');
    await until('it to be forgotten', () => kept().length === 0);
    await logsIn(dan);
    await app.place('tab-online');
    await rest(500);
    if (app.has('chat-header')) throw new Error('Not so: they have no chats yet');
    ok('logged out it is forgotten, and somebody without a chat starts with Friends');
  });
} finally {
  await today.close();
}
