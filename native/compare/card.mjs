// Somebody's card, and a webhook's, beside today's app. Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/card.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, clipboard, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { API, WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-card-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const PARTS = ['full', 'form', 'stream', 'plain', 'webhook', 'name'];
/** Of the window under its title bar, what's compared: the card and what's around it. */
const PAGE = { x: 300, y: 0, width: SIZE.width - 300, height: HEIGHT };
const AWAY = [600, 700];
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const picture = (size, look) => { const at = join(out, 'made.png'); execFileSync('convert', ['-size', size, look, at]); return readFileSync(at); };
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const signed = (...names) => Promise.all(names.map((name) => signUp(today.browser, name)));
  const [[ann, ben], [cid, dan]] = [await signed('ann', 'ben'), await signed('cid', 'dan')];
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const { id: guild, channels: [general] } = await anns('POST', 'guilds', { name: 'Club' }).then(({ id }) => anns('GET', `guilds/${id}`));
  const { code } = await anns('POST', `guilds/${guild}/invites`, {});
  for (const who of [ben, cid, dan]) await asked(who.page, 'POST', `invites/${code}`);
  const role = (name, color) => anns('POST', `guilds/${guild}/roles`, { name, color }).then(({ id }) => id);
  const [mods, cooks] = [await role('Moderators', 0x2ecc71), await role('Cooks', 0xe67e22)];
  await role('Somebody with a role whose name is long', null);
  const rolesOf = (who) => anns('GET', `guilds/${guild}/members`).then((all) => all.find((one) => Number(one.id) === who.id).role_ids.map(Number));
  await anns('PUT', `guilds/${guild}/members/${cid.id}/roles`, { roleIds: [mods, cooks] });
  await anns('PATCH', `guilds/${guild}/levels`, { enabled: true });
  await anns('PATCH', `guilds/${guild}/levels/members/${cid.id}`, { xp: 123456 });
  await asked(cid.page, 'PUT', 'profile', { displayName: 'Cid the Cook', customStatus: 'Cooking for everybody until the evening, and then some more', bio: 'I cook.\n\nAnd sometimes I bake: bread, cakes and whatever else there is.' });
  await asked(dan.page, 'PUT', 'profile', { bannerColor: 0x8e44ad });
  // Their banner, as Settings sends it.
  const banner = picture('680x240', 'gradient:#ff8800-#2255cc');
  const { uploadId, url } = await asked(cid.page, 'POST', 'profile/banner', { type: 'image/png', size: banner.length });
  const put = await fetch(url, { method: 'PUT', headers: { 'Content-Type': 'image/png' }, body: banner });
  check(put.ok, `the banner's stored: ${put.status}`);
  await asked(cid.page, 'POST', `profile/banner/${uploadId}/ready`, {});
  const { id: lounge } = await anns('POST', `guilds/${guild}/channels`, { name: 'lounge', type: 'voice', categoryId: general.category_id });
  const { id: hook, token } = await anns('POST', `channels/${general.id}/webhooks`, { name: 'Weather' });
  await asked(cid.page, 'POST', `channels/${general.id}/messages`, { content: `Good morning, <@${ben.id}>` });
  const posted = await fetch(`${API}/api/webhooks/${hook}/${token}?wait=true`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ content: 'It rains', username: 'Weather station' }) });
  check(posted.ok, `the webhook posts: ${posted.status}`);
  // The page's own connection says what's done.
  await cid.page.addInitScript(() => {
    const Theirs = window.WebSocket;
    window.WebSocket = class extends Theirs { constructor(...given) { super(...given); window.connection = this; } };
  });
  await cid.page.reload();
  await cid.page.waitForFunction(() => window.connection?.readyState === 1);
  await rest(1000);
  const cover = picture('96x96', 'gradient:#22aa66-#aa2266').toString('base64');
  const does = (activities) => cid.page.evaluate((all) => window.connection.send(JSON.stringify({ type: 'activity', activities: all })), activities);
  await does([
    { name: 'Hades', type: 0, details: 'In the garden', state: 'With friends', partySize: 2, partyMax: 4, start: Date.now() - 4000000 },
    { name: 'Feishin', type: 2, details: 'A song', state: 'Somebody', image: { data: cover }, imageText: 'An album', smallIcon: 'paused' },
  ]);
  // The server waits 15 s for whoever goes.
  await dan.page.close();
  const danLeft = Date.now();
  ok('a guild with members who have much to show');

  /** Ben shares his screen, as if. */
  const change = (path, said) => {
    if (path.endsWith(`/guilds/${guild}`) && said?.channels) {
      const quiet = { self_mute: false, self_deaf: false, self_video: false, listening: true };
      for (const channel of said.channels) if (channel.name === 'lounge') channel.voice = [{ user_id: ben.id, ...quiet, self_stream: true }];
    } else if (path.endsWith('/guilds') && Array.isArray(said)) for (const one of said) one.streams = [{ user_id: ben.id, channel_id: lounge, channel_name: 'lounge' }];
  };
  await page.route(/\/api\/guilds(\/\d+)?$/, async (route) => {
    const response = await route.fetch();
    const said = await response.json().catch(() => null);
    change(new URL(route.request().url()).pathname, said);
    await route.fulfill({ response, json: said });
  });
  await rest(16500 - (Date.now() - danLeft));

  const row = (who) => `.member-row[data-user-id="${who.id}"]`;
  const drawn = async (theme) => {
    const shot = async (what) => { await page.mouse.move(...AWAY); await rest(600); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PAGE }); };
    const card = async (press, what) => {
      await page.click(press);
      await page.waitForSelector('.member-card');
      await shot(what);
      await page.keyboard.press('Escape');
    };
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.waitForSelector('.member-row .activity-line-live');
    // What comes with later pieces.
    await page.addStyleTag({ content: '.threads-button, .channel-header .guild-search, .channel-header [class*="search"] { display: none !important; }' });
    await page.click(row(cid));
    await page.waitForSelector('.member-card');
    await shot('full');
    await page.click('.member-card >> text=Change');
    await page.click('.member-card button[aria-label="Add role"]');
    await page.evaluate(() => { document.querySelector('.member-card').scrollTop = 9999; });
    await shot('form');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await card(row(ben), 'stream');
    await card(row(dan), 'plain');
    await card('.message-author:has-text("Weather station")', 'webhook');
    await card('.message-author:has-text("Cid")', 'name');
  };

  const DISPLAY = process.env.DRIVE_DISPLAY ?? ':92';
  await used(out, { display: DISPLAY, theme: themes[0], change }, async (first, { mine, start }) => {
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
      await app.place('member Cid the Cook');
      await app.place('author Weather station');
      await rest(700);
    };
    const opened = async (what) => { await app.click(what); await app.place('card'); await rest(400); };
    const closed = async () => { await app.key('Escape'); await app.gone('card'); };
    const seen = async (theme) => {
      const shot = async (what) => { await away(); await rest(500); await app.picture(join(out, `${what}-${theme}-native.png`)); };
      await goes();
      await opened('member Cid the Cook');
      await shot('full');
      await app.click('change-level');
      await app.place('amount');
      await rest(300);
      await app.wheel('card', 20);
      await rest(300);
      await app.click('add-role');
      await app.place('search-roles');
      await app.wheel('card', 20);
      await shot('form');
      await app.key('Escape');
      await app.gone('search-roles');
      await closed();
      for (const [press, what] of [['member ben', 'stream'], ['member dan', 'plain'], ['author Weather station', 'webhook'], ['author Cid the Cook', 'name']]) {
        await opened(press === 'member ben' || press === 'member dan' ? `member ${press.endsWith('ben') ? ben.name : dan.name}` : press);
        await shot(what);
        await closed();
      }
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
    // Pressed again, elsewhere, and somebody else.
    await opened('member Cid the Cook');
    await app.click('member Cid the Cook');
    await app.gone('card');
    await opened('member Cid the Cook');
    await app.click(`member ${ben.name}`);
    await rest(500);
    check(app.has('card') && !app.has('remove Cooks'), "pressing somebody else has their card");
    await app.click('message-box');
    await app.gone('card');
    await app.type('typed');
    ok('opened and closed from the list');

    // Their roles.
    await opened('member Cid the Cook');
    await app.wheel('card', 20);
    await rest(300);
    await app.click('remove Cooks');
    await until('the role to be taken', async () => !(await rolesOf(cid)).includes(cooks));
    await app.gone('remove Cooks');
    await app.click('add-role');
    await app.place('search-roles');
    await rest(200);
    await app.type('coo');
    await app.gone('give Somebody with a role whose name is long');
    await app.key('Return');
    await until('the role to be given', async () => (await rolesOf(cid)).includes(cooks));
    await app.place('remove Cooks');
    ok('a role is taken and given');

    // Their level.
    const xp = async () => (await anns('GET', `guilds/${guild}/levels/members/${cid.id}`)).xp;
    const had = await xp();
    await app.wheel('card', -20);
    await rest(300);
    await app.wheel('card', 5);
    await rest(300);
    await app.click('change-level');
    await app.place('amount');
    await rest(200);
    await app.type('7x');
    await app.key('Return');
    await rest(500);
    check(await xp() === had, 'what is no number is not sent');
    await app.key('BackSpace');
    await app.key('Return');
    await until('the level to be set', async () => await xp() === 700);
    await app.gone('amount');
    await rest(500);
    await away();
    await app.picture(join(out, 'changed.png'));
    await closed();
    ok('a level is set');

    // From messages.
    const copied = (id) => { try { return clipboard(DISPLAY) === String(id); } catch { return false; } };
    await opened('picture Cid the Cook');
    await closed();
    await app.click('author Cid the Cook', 3);
    await rest(500);
    await app.picture(join(out, 'person-menu.png'));
    await app.key('Escape');
    await rest(300);
    // Whom it speaks of, right under the name.
    const [left, top] = await app.place('author Cid the Cook');
    await app.click([Math.round(left + 148), Math.round(top + 34)], 3);
    await rest(400);
    await app.key('Up');
    await app.key('Return');
    await until('the id of whom it speaks of', () => copied(ben.id));
    await app.click('author Weather station', 3);
    await rest(400);
    await app.picture(join(out, 'webhook-menu.png'));
    await app.key('Down');
    await app.key('Down');
    await app.key('Return');
    await until('its id to be copied', () => copied(hook));
    await app.click('picture Weather station', 3);
    await rest(400);
    await app.key('Down');
    await app.key('Return');
    await app.place('confirm');
    await rest(300);
    await app.picture(join(out, 'asked.png'));
    await app.click('confirm');
    await until('it to be blocked', async () => (await anns('GET', 'blocks')).webhooks.length === 1);
    ok("names and pictures have cards and menus, a webhook's too");
  });
} finally {
  await today.close();
}
