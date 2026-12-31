// A guild's text channel: its header, who wrote what, what may be done there, muting it, and going far back and forth in it,
// beside today's app. Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/channel.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// --pictures: only those. --acting: only what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to
// be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { API, WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-channel-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar, what's compared. */
const PAGE = { x: 332, y: 0, width: SIZE.width - 332, height: HEIGHT };
const PARTS = ['page', 'closed', 'muting', 'muted', 'older', 'empty'];
const AWAY = [200, 700];
const [VIEW, ADD_REACTIONS, SEND, MANAGE_MESSAGES, PIN] = [1 << 0, 1 << 2, 1 << 1, 1 << 3, 1 << 15];
const MANY = 130;
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const { signUp } = await import('../../e2e/helpers.mjs');
const today = await startToday();

try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild } = await bens('POST', 'guilds', { name: 'Club' });
  const { code } = await bens('POST', `guilds/${guild}/invites`, {});
  await asked(page, 'POST', `invites/${code}`);
  const { channels: [general], categories: [texts], roles: [everyone] } = await bens('GET', `guilds/${guild}`);
  const makes = async (name, more = {}) => (await bens('POST', `guilds/${guild}/channels`, { name, categoryId: texts.id, ...more })).id;
  const role = async (name, color, who) => {
    const { id } = await bens('POST', `guilds/${guild}/roles`, { name, color });
    await bens('PUT', `guilds/${guild}/members/${who.id}/roles`, { roleIds: [id] });
    return id;
  };
  const mods = await role('Mods', 0x2ecc71, ann);
  await role('Keepers', 0xe67e22, ben);
  const deny = (channel, bits) => bens('PUT', `guilds/${guild}/channels/${channel}/overrides/role/${everyone.id}`, { allow: 0, deny: bits });
  const [closed, long, empty] = [await makes('closed', { private: true, roleIds: [mods] }), await makes('long'), await makes('empty')];
  const topic = 'What happened here, and what is going to happen, as far as anybody knows, which is told in more words than there is ever room for';
  await bens('PATCH', `guilds/${guild}/channels/${closed}`, { topic });
  await deny(closed, VIEW | SEND | ADD_REACTIONS);
  const says = async (channel, content, more = {}) => (await bens('POST', `channels/${channel}/messages`, { content, ...more })).id;
  const hook = async (channel, name) => {
    const { id, token } = await bens('POST', `channels/${channel}/webhooks`, { name });
    return async (body) => {
      const answer = await fetch(`${API}/api/webhooks/${id}/${token}?wait=true`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
      check(answer.ok, `the webhook posts: ${answer.status}`);
      return Number((await answer.json()).id);
    };
  };
  // Its bot has a role of its own, with no colour.
  const { id: application, token } = await bens('POST', 'applications', { name: 'Chess' });
  await bens('POST', 'oauth2/authorize', { client_id: String(application), guild_id: guild, permissions: '3072' });
  const bot = async (channel, content) => {
    const answer = await fetch(`${API}/api/v10/channels/${channel}/messages`, { method: 'POST', headers: { Authorization: `Bot ${token}`, 'Content-Type': 'application/json' }, body: JSON.stringify({ content }) });
    check(answer.ok, `the bot posts: ${answer.status}`);
  };
  const weather = await hook(general.id, 'Weather');
  await says(general.id, 'Good morning, all of you');
  await asked(page, 'POST', `channels/${general.id}/messages`, { content: 'And to you' });
  const rain = await weather({ content: 'Rain from noon' });
  await weather({ content: 'And wind' });
  await weather({ content: 'Said by another name', username: 'Storms' });
  await bot(general.id, 'Your move in **game 12**');
  const reply = await says(general.id, 'Then I stay in', { replyTo: rain });
  await says(general.id, `<@&${mods}> look at this`);
  await bens('POST', `guild-messages/${reply}/reactions`, { emoji: '👍' });
  await asked(page, 'POST', `guild-messages/${reply}/reactions`, { emoji: '👍' });
  await bens('PUT', `guild-messages/${rain}/pin`);
  const poll = { q: 'Lunch?', multi: false, open: false, h: true, r: 'rrrrrrr1', o: [{ id: 'aaaaaaa1', t: 'Pizza', e: '🍕' }, { id: 'aaaaaaa2', t: 'Soup' }] };
  const lunch = await says(general.id, `poll:v1:${JSON.stringify(poll)}`);
  await bens('POST', `guild-messages/${lunch}/reactions`, { emoji: 'poll:aaaaaaa1' });
  const told = await says(closed, 'Only this is to be read');
  await bens('POST', `guild-messages/${told}/reactions`, { emoji: '👍' });
  const all = [];
  for (let at = 1; at <= MANY; at += 1) all.push(await says(long, `Message ${at}`));
  await bens('PUT', `guild-messages/${all[9]}/pin`);
  await asked(page, 'POST', `channels/${long}/read`, { messageId: all.at(-1) }).catch(() => {});
  ok('a guild with everything in it');

  const opened = async (channel, sees) => {
    await page.goto(`${WEB}/guild/${guild}/${channel}`);
    await page.waitForSelector(sees);
    // What comes with later pieces.
    await page.addStyleTag({ content: '.member-list, .threads-button, .channel-header-button:not(.mute-button):not(.pins-button), .channel-header .guild-search, .channel-header [class*="search"] { display: none !important; }' });
    await page.mouse.move(...AWAY);
  };
  const saying = (words) => `.message-scroller :text("${words}")`;
  const drawn = async (theme) => {
    const shot = async (what) => { await rest(600); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PAGE }); };
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await opened(general.id, '.message-scroller .poll');
    await shot('page');
    await opened(empty, '.channel-header');
    await shot('empty');
    await opened(closed, saying('Only this'));
    await shot('closed');
    await page.click('.mute-button');
    await page.waitForSelector('.channel-mute-menu');
    await page.mouse.move(...AWAY);
    await shot('muting');
    await page.keyboard.press('Escape');
    await opened(long, saying(`Message ${MANY}`));
    await page.click('.pins-button');
    await page.click('.pinned-message button:has-text("Jump")');
    await page.waitForSelector('.jump-to-present');
    await page.keyboard.press('Escape');
    await page.mouse.move(...AWAY);
    // Until it isn't lit any more.
    await rest(2500);
    await shot('older');
  };
  const mutedToday = async (theme) => {
    await opened(closed, saying('Only this'));
    await page.click('.mute-button.muted');
    await page.waitForSelector('.channel-mute-menu');
    await page.mouse.move(...AWAY);
    await rest(600);
    await page.screenshot({ path: join(out, `muted-${theme}-today.png`), clip: PAGE });
    await page.keyboard.press('Escape');
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':93', theme: themes[0] }, async (app, { mine, start }) => {
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const away = () => app.move([AWAY[0], AWAY[1] + 32]);
    const goes = async (name) => { await app.place(`channel ${name}`); await rest(300); await app.click(`channel ${name}`); await rest(900); await away(); };
    const seen = async (theme) => {
      const shot = async (what) => { await rest(600); await app.picture(join(out, `${what}-${theme}-native.png`)); };
      if (!app.has('channel general')) await app.click('guild Club');
      await goes('general');
      await shot('page');
      await goes('empty');
      await shot('empty');
      await goes('closed');
      await shot('closed');
      await app.click('mute');
      await app.place('For 1 hour');
      await away();
      await shot('muting');
      await app.key('Escape');
      await goes('long');
      await app.click('pins');
      await app.click(`jump ${all[9]}`);
      await app.place('to-present');
      await app.key('Escape');
      await app.gone('pins-panel');
      await away();
      await rest(2500);
      await shot('older');
    };
    const mutedNative = async (theme) => {
      await goes('closed');
      await app.click('mute');
      await app.place('Unmute Channel');
      await away();
      await rest(600);
      await app.picture(join(out, `muted-${theme}-native.png`));
      await app.key('Escape');
      await app.gone('Unmute Channel');
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        await asked(page, 'PUT', `channels/${closed}/mute`, { duration: null });
        await Promise.all([mutedToday(theme), mutedNative(theme)]);
        await asked(page, 'DELETE', `channels/${closed}/mute`);
        for (const what of PARTS) {
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${PAGE.width}x${PAGE.height}+${PAGE.x}+${PAGE.y + 32}`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    if (!app.has('channel general')) await app.click('guild Club');
    /** Today's app has everything where this one does: where something is there. */
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    const at = async (what) => {
      await page.waitForSelector(what);
      await rest(500);
      const { x, y, width, height } = await page.locator(what).last().boundingBox();
      return [Math.round(x + width / 2), Math.round(y + height / 2 + 32)];
    };
    const messages = async (channel) => (await asked(page, 'GET', `channels/${channel}/messages?limit=50`));
    const one = async (channel, id) => (await messages(channel)).find((it) => it.id === id);

    await opened(general.id, '.message-scroller .poll');
    await goes('general');
    // A webhook's: reported, and blocked with that.
    await app.click(await at(saying('Said by another name')), 3);
    await app.click('Report Message');
    await app.click('spam');
    check(!app.has('share'), 'the server can read it itself');
    await app.click('also-block');
    await app.click('send');
    await app.click('done');
    await until('it to be blocked', async () => (await asked(page, 'GET', 'blocks')).webhooks.length === 1);
    await app.place('unhide');
    ok("a webhook's message is reported, and it's blocked");
    await asked(page, 'DELETE', `blocks/webhooks/${(await asked(page, 'GET', 'blocks')).webhooks[0].id}`);
    await app.gone('unhide');

    await app.click('message-box');
    await app.type('Written here');
    await app.key('Return');
    await until('it to be there', async () => (await messages(general.id)).some((it) => it.content === 'Written here'));
    const mine_ = (await messages(general.id)).find((it) => it.content === 'Written here').id;
    await app.click(await at(saying('Written here')), 3);
    await app.click('Edit Message');
    await app.key('End');
    await app.type(' and changed');
    await app.key('Return');
    await until('it to be changed', async () => (await one(general.id, mine_))?.content === 'Written here and changed');
    ok('written and changed');

    // What isn't hers she can't pin or delete, until she may.
    const looks = async (channel, words, has, hasNot) => {
      await app.click(await at(saying(words)), 3);
      for (const item of has) await app.place(item);
      for (const item of hasNot) check(!app.has(item), `no "${item}" for "${words}"`);
      await app.key('Escape');
      await app.gone(has[0]);
    };
    await looks(general.id, 'Then I stay in', ['Reply', 'Report Message'], ['Delete Message', 'Pin Message', 'Edit Message']);
    const { roles } = await bens('GET', `guilds/${guild}`);
    const { permissions } = roles.find((it) => it.id === mods);
    await bens('PATCH', `guilds/${guild}/roles/${mods}`, { permissions: permissions | MANAGE_MESSAGES | PIN });
    await rest(800);
    await looks(general.id, 'Then I stay in', ['Reply', 'Report Message', 'Delete Message', 'Pin Message'], ['Edit Message']);
    ok('what may be done follows her roles');

    // A poll that hides its votes says who voted for what once it's over.
    await app.click(await at('.message-scroller .poll-option >> nth=1'));
    await app.click('vote');
    await until('her vote', async () => (await one(general.id, lunch)).hidden_voters === 2);
    await bens('PUT', `guild-messages/${lunch}`, { content: `poll:v1:${JSON.stringify({ ...poll, x: Math.floor(Date.now() / 1000) })}` });
    await bens('POST', `polls/guild/${lunch}/end`, {});
    await rest(4000);
    await app.picture(join(out, 'revealed.png'));
    ok('a poll with hidden votes is over');

    // What others do is seen at once.
    const added = await says(general.id, 'Said meanwhile');
    await until('it to be seen', () => app.has('message-box'));
    await rest(500);
    await bens('PUT', `guild-messages/${added}`, { content: 'Said otherwise' });
    await bens('PUT', `guild-messages/${added}/pin`);
    await bens('POST', `guild-messages/${added}/reactions`, { emoji: '🎉' });
    await bens('DELETE', `guild-messages/${mine_}`);
    await rest(800);
    await app.picture(join(out, 'live.png'));
    await app.click('pins');
    await app.place(`message ${added}`);
    await app.key('Escape');
    ok('what others write, change, pin and delete is seen at once');

    // Nothing can be written, and only one's own reaction taken back.
    await goes('closed');
    check(!app.has('message-box'), 'nothing can be written');
    await app.click('reaction');
    await rest(600);
    check((await one(closed, told)).reactions.length === 1, 'she may not react');
    await bens('PUT', `guilds/${guild}/channels/${closed}/overrides/role/${everyone.id}`, { allow: 0, deny: VIEW | ADD_REACTIONS });
    await app.place('message-box');
    ok('closed, and then not any more');

    await app.click('mute');
    await app.click('For 3 hours');
    const isMuted = async () => (await asked(page, 'GET', 'channel-mutes')).some((it) => Object.values(it).includes(closed));
    await until('it to be muted', isMuted);
    await rest(400);
    await app.click('mute');
    await app.click('Unmute Channel');
    await until('it not to be', async () => !(await isMuted()));
    ok('muted under the bell, and not any more');

    // Far back, on from there, and back to what's new.
    await goes('long');
    await app.click('pins');
    await app.click(`jump ${all[9]}`);
    await app.place('to-present');
    await app.key('Escape');
    await says(long, 'New meanwhile');
    await rest(500);
    await app.picture(join(out, 'far-back.png'));
    check(app.has('to-present'), 'what is new is not put after what is old');
    await app.click('to-present');
    await app.gone('to-present');
    await rest(700);
    await app.picture(join(out, 'present.png'));
    await app.click('pins');
    await app.click(`jump ${all[9]}`);
    await app.place('to-present');
    await app.key('Escape');
    for (let times = 0; times < 60 && app.has('to-present'); times += 1) { await app.wheel([700, 400], 10); await rest(150); }
    check(!app.has('to-present'), 'it reaches the newest by itself');
    await app.wheel([700, 400], 40);
    await rest(500);
    await app.picture(join(out, 'reached.png'));
    ok('brought far back, on from there, and to the present again');

    // Gone: elsewhere in the guild.
    await bens('DELETE', `guilds/${guild}/channels/${long}`);
    await app.gone('channel long');
    await app.place('message-box');
    await goes('empty');
    await bens('PATCH', `guilds/${guild}/channels/${empty}`, { name: 'fuller' });
    await app.place('channel fuller');
    await rest(400);
    await app.picture(join(out, 'renamed.png'));
    ok('one that is gone is left, and one that is renamed called so');
  });
} finally {
  await today.close();
}
