// Who's in a guild, beside its channel, beside today's app. Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/members.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-members-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar, what's compared: the header and the list. */
const PAGE = { x: SIZE.width - 480, y: 0, width: 480, height: HEIGHT };
const PARTS = ['list', 'over', 'menu'];
const AWAY = [600, 400];
const MANY = 400;
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const signed = (...names) => Promise.all(names.map((name) => signUp(today.browser, name)));
  const [[ann, ben], [cid, dan, eve]] = [await signed('ann', 'ben'), await signed('cid', 'dan', 'eve')];
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const { id: guild, channels: [general] } = await anns('POST', 'guilds', { name: 'Club' }).then(({ id }) => anns('GET', `guilds/${id}`));
  const { code } = await anns('POST', `guilds/${guild}/invites`, {});
  for (const who of [ben, cid, dan, eve]) await asked(who.page, 'POST', `invites/${code}`);
  const role = async (name, color, more, ...who) => {
    const { id } = await anns('POST', `guilds/${guild}/roles`, { name, color });
    await anns('PATCH', `guilds/${guild}/roles/${id}`, more);
    for (const one of who) await anns('PUT', `guilds/${guild}/members/${one.id}/roles`, { roleIds: [id] });
    return id;
  };
  const mods = await role('Moderators with a name that is long', 0x2ecc71, { hoist: true }, ben);
  await role('Cooks', 0xe67e22, {}, cid, eve);
  await anns('POST', `guilds/${guild}/channels`, { name: 'lounge', type: 'voice', categoryId: general.category_id });
  const { id: application } = await anns('POST', 'applications', { name: 'Chess' });
  await anns('POST', 'oauth2/authorize', { client_id: String(application), guild_id: guild, permissions: '3072' });
  await anns('PATCH', `guilds/${guild}/levels`, { enabled: true, levelShort: 'star' });
  const earns = (who, xp) => anns('PATCH', `guilds/${guild}/levels/members/${who.id}`, { xp });
  await earns(cid, 1250);
  await earns(dan, 123456);
  await earns(eve, 10);
  cid.shown = 'Cid with quite a long name here';
  await asked(cid.page, 'PUT', 'profile', { displayName: cid.shown });
  // The page's own connection says what's played.
  await cid.page.addInitScript(() => {
    const Theirs = window.WebSocket;
    window.WebSocket = class extends Theirs { constructor(...given) { super(...given); window.connection = this; } };
  });
  await cid.page.reload();
  await cid.page.waitForFunction(() => window.connection?.readyState === 1);
  await rest(1500);
  await cid.page.evaluate(() => window.connection.send(JSON.stringify({ type: 'activity', activities: [{ name: 'Hades and other games', type: 0, start: Date.now() }] })));
  // The server waits 15 s for whoever goes.
  await dan.page.close();
  const [danLeft, isOff] = [Date.now(), 16500];
  ok('a guild with members, roles, levels and a bot');

  /** Ben shares his screen, as if, and there can be many more. */
  let isFull = false;
  const change = (path, said) => {
    const more = Array.from({ length: isFull ? MANY : 0 }, (_, at) => 900000 + at);
    if (path.endsWith(`/guilds/${guild}`) && said?.channels) {
      const quiet = { self_mute: false, self_deaf: false, self_stream: false, self_video: false, listening: true };
      for (const channel of said.channels) if (channel.name === 'lounge') channel.voice = [{ user_id: ben.id, ...quiet, self_stream: true }];
    } else if (path.endsWith('/guilds') && Array.isArray(said)) {
      for (const one of said) one.streams = [{ user_id: ben.id, channel_id: 1, channel_name: 'lounge' }];
    } else if (path.endsWith(`/guilds/${guild}/members`)) {
      said.push(...more.map((id) => ({ ...said[0], id, username: `person${id - 900000}`, display_name: null, avatar: null, role_ids: [], xp: 0, bot: 0 })));
    } else if (path.endsWith(`/channels/${general.id}/members`)) said.push(...more);
  };
  await page.route(/\/api\/(guilds|(guilds|channels)\/\d+(\/members)?)$/, async (route) => {
    const response = await route.fetch();
    const said = await response.json().catch(() => null);
    change(new URL(route.request().url()).pathname, said);
    await route.fulfill({ response, json: said });
  });
  await rest(isOff - (Date.now() - danLeft));
  const row = (who) => `.member-row[data-user-id="${who.id}"]`;
  const drawn = async (theme) => {
    const shot = async (what) => { await rest(500); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PAGE }); };
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.waitForSelector('.member-row .activity-line-live');
    // What comes with later pieces.
    await page.addStyleTag({ content: '.threads-button, .channel-header .guild-search, .channel-header [class*="search"] { display: none !important; }' });
    await page.mouse.move(...AWAY);
    await shot('list');
    await page.hover(row(dan));
    await shot('over');
    await page.click(row(ben), { button: 'right', position: { x: 20, y: 20 } });
    await page.waitForSelector('[role="menuitem"]');
    await page.mouse.move(...AWAY);
    await shot('menu');
    await page.keyboard.press('Escape');
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':92', theme: themes[0], change }, async (first, { mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const away = () => app.move([AWAY[0], AWAY[1] + 32]);
    const goes = async () => {
      if (!app.has('channel general')) await app.click('guild Club');
      await app.place('channel general');
      await rest(300);
      await app.click('channel general');
      await app.place('guild-members');
      await away();
      await rest(700);
    };
    const named = (who) => `member ${who.shown ?? who.name}`;
    const right = async (what) => { const [x, y] = await app.place(what); await app.click([Math.round(x + 20), Math.round(y + 20)], 3); };
    const seen = async (theme) => {
      const shot = async (what) => { await rest(500); await app.picture(join(out, `${what}-${theme}-native.png`)); };
      await goes();
      await shot('list');
      await app.move(named(dan));
      await shot('over');
      await right(named(ben));
      await rest(200);
      await away();
      await shot('menu');
      await app.key('Escape');
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const what of PARTS) {
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${PAGE.width}x${PAGE.height}+${PAGE.x}+${PAGE.y + 32}`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    await goes();
    await app.click('show-members');
    await app.gone('guild-members');
    await rest(700);
    app = await start();
    await app.place('chat-header');
    await rest(700);
    check(!app.has('guild-members'), 'it stays hidden after a start');
    await app.click('show-members');
    await app.place('guild-members');
    ok('hidden, kept so, and shown again');

    // Somebody goes, and somebody gets another role.
    const height = async (who) => (await app.place(named(who)))[1];
    const before = await height(eve);
    await eve.page.close();
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.waitForSelector(`${row(eve)} .status-icon.offline`, { timeout: 40000 });
    await rest(1000);
    check(await height(eve) > before, 'whoever goes is among the others');
    await anns('PUT', `guilds/${guild}/members/${cid.id}/roles`, { roleIds: [mods] });
    await rest(700);
    await away();
    await app.picture(join(out, 'moved.png'));
    ok('they move as they go and get roles');

    // Out, and banned.
    const deedIsDone = async (who, down) => {
      await right(named(who));
      await rest(300);
      for (let at = 0; at < down; at += 1) await app.key('Down');
      await app.key('Return');
      await app.place('confirm');
      await rest(400);
      await app.picture(join(out, `asked-${down}.png`));
      await app.click('confirm');
    };
    const deed = async (who, down) => { await deedIsDone(who, down); await app.gone(named(who)); };
    await deed(eve, 4);
    await deed(ben, 5);
    const bans = await anns('GET', `guilds/${guild}/bans`);
    check(bans.length === 1 && Number(bans[0].id ?? bans[0].user_id) === ben.id, `only ben is banned: ${JSON.stringify(bans.map((one) => Object.keys(one)))}`);
    ok('kicked and banned, once it is sure');

    await deedIsDone(cid, 3);
    await until('the guild to be cid\'s', async () => (await anns('GET', `guilds/${guild}`)).owner === cid.id);
    await rest(500);
    await right(named(cid));
    await rest(300);
    await app.picture(join(out, 'given.png'));
    await app.key('Escape');
    ok('given to somebody else, and nothing to be done with them any more');

    // Many of them.
    isFull = true;
    await rest(300);
    app = await start();
    await app.place('member person0');
    await rest(700);
    const from = Date.now();
    for (let at = 0; at < 30; at += 1) await app.wheel('guild-members', 5);
    await rest(900);
    await app.picture(join(out, 'many.png'));
    console.log(`  ${MANY} more scrolled in ${Date.now() - from - 900} ms`);
    ok('a long list is scrolled to its end');
  });
} finally {
  await today.close();
}
