// Taking somebody from one voice channel to another, with the real program and two people in today's app in Chrome: how it looks
// held, beside today's, and what it does.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins
//   node compare/voice-move.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// --pictures: only those. --acting: only what it does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { LONG } from './sharing.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-voice-move-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const LIST = { x: 72, y: 0, width: 420, height: 420 };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const { fakeMicArgs, makeFriends, signUp } = await import('../../e2e/helpers.mjs');
const { PERMISSIONS } = await import('../../client/src/utils/permissions.js');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-voice-move-room-'));

const today = await startToday(fakeMicArgs());
let room;
try {
  room = await quietRoom(folder);
  const [ann, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben, cat);
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const { id: guild } = await anns('POST', 'guilds', { name: 'Club' });
  const { code } = await anns('POST', `guilds/${guild}/invites`, {});
  for (const one of [ben, cat]) await asked(one.page, 'POST', `invites/${code}`);
  const layout = () => anns('GET', `guilds/${guild}`);
  const { channels: [general], roles } = await layout();
  const everyone = (roles ?? await anns('GET', `guilds/${guild}/roles`)).find((role) => role.is_everyone).id;
  const makes = async (name) => (await anns('POST', `guilds/${guild}/channels`, { name, type: 'voice' })).id;
  const [lounge, stage, closed] = [await makes('lounge'), await makes('stage'), await makes('closed')];
  await anns('PUT', `guilds/${guild}/channels/${closed}/overrides/role/${everyone}`, { allow: 0, deny: 1 << 12 });
  const inside = async (channel) => (await layout()).channels.find((one) => one.id === channel).voice.map((one) => one.user_id);
  const isIn = async (one, channel) => (await inside(channel)).includes(one.id);
  const goes = async (one, channel) => {
    await one.page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await one.page.click(`.guild-channel-link:has-text("${channel}")`, LONG);
    await one.page.waitForSelector('.voice-view-controls', LONG);
    if (await one.page.isVisible('.voice-view-controls button[aria-label="Mute"]')) await one.page.click('.voice-view-controls button[aria-label="Mute"]');
  };
  await goes(ben, 'lounge');
  await goes(cat, 'stage');
  ok('a guild with somebody in two voice channels');

  /** Only a member, and one who's a bot. */
  let [isMember, isBot] = [false, false];
  const change = (path, said) => {
    if (isMember && said?.my_permissions != null) said.my_permissions = Number(BigInt(said.my_permissions) & ~BigInt(PERMISSIONS.ADMINISTRATOR));
    if (isBot && Array.isArray(said)) for (const one of said) if (one?.username === cat.name) one.bot = 1;
  };

  // Held over a voice channel, and over who's in it.
  const HELD = { channel: 'stage', open: 'general' };
  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.addStyleTag({ content: '.guild-events-button { display: none !important; }' });
    const middle = async (selector, text) => {
      const { x, y, width, height } = await page.locator(selector, { hasText: text }).boundingBox();
      return [x + width / 2, y + height / 2];
    };
    await page.locator('.voice-member', { hasText: cat.name }).waitFor();
    await rest(600);
    for (const [what, over] of Object.entries(HELD)) {
      const [x, y] = await middle('.voice-member', ben.name);
      const [, there] = await middle('.guild-channel', over);
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x, y + 10);
      await page.mouse.move(x, there, { steps: 4 });
      await rest(400);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: LIST });
      await page.mouse.move(x, y);
      await page.mouse.up();
      await rest(200);
    }
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':94', theme: themes[0], env: room.env, change }, async (first, { mine, start }) => {
    let app = first;
    const named = (one) => (typeof one === 'string' ? `channel ${one}` : `in voice ${one.name}`);
    const middle = async (one) => { const [x, y, width, height] = await app.place(named(one)); return [x + width / 2, y + height / 2]; };
    const holds = async (one, over) => {
      const [x, y] = await middle(one);
      const [, there] = await middle(over);
      await app.grab([x, y]);
      await app.move([x, y + 10]);
      await app.move([x, (y + there) / 2]);
      await app.move([x, there]);
      await rest(200);
      return [x, y];
    };
    const drags = async (...way) => { await holds(...way); await app.drop(); };
    const opens = async () => {
      await app.click('guild Club');
      await app.place(named(ben));
      await app.click('channel general');
      await app.place('message-box');
      await rest(300);
    };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');

    if (!process.argv.includes('--acting')) {
      const seen = async (theme) => {
        await opens();
        for (const [what, over] of Object.entries(HELD)) {
          const from = await holds(ben, over);
          await rest(250);
          await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
          await app.move(from);
          await app.drop();
          await rest(200);
        }
      };
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const what of Object.keys(HELD)) {
          const [native, now] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${LIST.width}x${LIST.height}+${LIST.x}+${LIST.y + 32}`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, now, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
      check(await isIn(ben, lounge) && await isIn(cat, stage), 'nobody was moved');
      return;
    }

    // ---- to another channel
    await opens();
    await holds(ben, 'stage');
    check(app.has('carried') && app.has('goes-there'), 'held over a voice channel: they are at the pointer, and it is outlined');
    await app.drop();
    await until('ben to be moved', async () => await isIn(ben, stage) && !(await isIn(ben, lounge)));
    await app.gone('carried');
    check(!app.has('goes-there') && !app.has('voice-page'), 'let go there, their own app went; it was no click on the channel');
    await until('two in one channel', async () => (await middle(cat))[1] !== (await middle(ben))[1]);
    await rest(400);
    await goes(cat, 'lounge');
    await until('cat to be listed there', async () => (await middle(cat))[1] < (await middle('stage'))[1]);
    await drags(ben, cat);
    await until('ben to be moved', () => isIn(ben, lounge));
    ok("let go over who's in one, too");

    // ---- where they don't go
    await until('ben to be listed there', async () => (await middle(ben))[1] < (await middle('stage'))[1]);
    await rest(400);
    await holds(ben, 'general');
    check(app.has('carried') && !app.has('goes-there'), 'over a text channel nothing is outlined');
    await app.drop();
    await holds(ben, 'lounge');
    check(app.has('carried') && !app.has('goes-there'), 'nor over their own');
    await app.drop();
    await app.gone('carried');
    await rest(500);
    check(await isIn(ben, lounge) && app.has('message-box'), 'and they stay where they were');
    await drags(ben, 'closed');
    await app.place('toast');
    await app.picture(join(out, 'refused.png'), { moves: true });
    check(await isIn(ben, lounge), "where they may not go they aren't taken, and it's said");

    // ---- ourselves, and a press that goes nowhere
    await app.click('channel lounge');
    await app.place('voice-leave');
    await app.click('mute');
    await app.place(named(ann));
    await rest(500);
    await drags(ann, 'stage');
    await until('us to be moved', () => isIn(ann, stage));
    await app.place('voice Connected');
    ok('ourselves: this app goes there');
    await drags(ann, 'lounge');
    await until('us to be back', () => isIn(ann, lounge));
    await app.place('voice Connected');
    await rest(800);
    await app.click(await middle(ben));
    await app.place('volume-menu');
    ok('a press alone is still how loud they are');
    await app.key('Escape');
    await app.click('hang-up');
    await app.gone('call-bar');

    // ---- not for everybody
    isBot = true;
    app = await start();
    await opens();
    await holds(cat, 'stage');
    check(!app.has('carried'), "a bot can't be taken");
    await app.drop();
    isBot = false;
    isMember = true;
    app = await start();
    await opens();
    await holds(ben, 'stage');
    check(!app.has('carried'), 'nor can anybody by a member');
    await app.drop();
    await rest(500);
    check(await isIn(ben, lounge) && await isIn(cat, lounge), 'nobody was moved by that');
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
