// Who may do what in a channel or a category, beside today's app, as somebody who manages it but isn't its owner. Needs
// cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/channel-permissions.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { mkdirSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-channel-permissions-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const DIALOG = { x: 220, y: 0, width: 660, height: HEIGHT };
const [VIEW, SEND, REACT] = [1, 2, 4];
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const [ann, ben, cid] = await Promise.all(['ann', 'ben', 'cid'].map((name) => signUp(today.browser, name)));
  const { page } = ben;
  const anns = (method, path, body) => asked(ann.page, method, path, body);
  const { id: guild } = await anns('POST', 'guilds', { name: 'Club' });
  const { code } = await anns('POST', `guilds/${guild}/invites`, {});
  for (const who of [ben, cid]) await asked(who.page, 'POST', `invites/${code}`);
  const layout = () => anns('GET', `guilds/${guild}`);
  const { channels: [general], categories: [texts], roles: [everyone] } = await layout();
  // A new one's below the others. ben may change channels and roles, but not manage messages.
  const role = async (name, more) => (await anns('POST', `guilds/${guild}/roles`, { name, ...more })).id;
  const [admins, mods, cooks] = [
    await role('Admins', { color: 0xe74c3c }), await role('Mods', { permissions: (1 << 4) | (1 << 5) }), await role('Cooks', { color: 0xe67e22 }),
  ];
  await role('Bakers');
  await anns('PUT', `guilds/${guild}/members/${ben.id}/roles`, { roleIds: [mods] });
  const films = (await anns('POST', `guilds/${guild}/channels`, { name: 'films', categoryId: texts.id })).id;
  const own = (channel) => anns('GET', `guilds/${guild}/channels/${channel}/overrides`);
  const ofCategory = () => anns('GET', `guilds/${guild}/categories/${texts.id}/overrides`);
  const sets = (kind, id, allow, deny) => anns('PUT', `guilds/${guild}/channels/${films}/overrides/${kind}/${id}`, { allow, deny });
  await sets('role', admins, SEND, 0);
  await sets('role', cooks, SEND, REACT);
  await sets('member', cid.id, 0, SEND);
  ok('a guild with roles, and a channel that is different for some');

  /** What's opened for each picture, in today's app and in this one. */
  const menu = async (over, item) => { await over.click({ button: 'right' }); await page.click(`[role="menuitem"]:has-text("${item}")`); };
  const row = (name) => page.locator('.guild-channel', { hasText: name });
  const opened = async (over, item) => {
    await menu(over, item);
    await page.click('.settings-tab:has-text("Permissions")');
    await page.waitForSelector('.override-grid');
    await page.waitForFunction((has) => document.querySelectorAll('.override-targets option').length > has, 2);
  };
  const target = (name) => page.click(`.override-target:has-text("${name}")`);
  const theirs = {
    overview: () => menu(row('films'), 'Edit Channel'),
    synced: () => opened(row('general'), 'Edit Channel'),
    channel: () => opened(row('films'), 'Edit Channel'),
    role: async () => { await theirs.channel(); await target('Cooks'); },
    locked: async () => { await theirs.channel(); await target('Admins'); },
    member: async () => { await theirs.channel(); await target('@cid'); await page.locator('.vc-dialog-body').evaluate((it) => { it.scrollTop = 9999; }); },
    category: () => opened(page.locator('.guild-category-header').first(), 'Edit Category'),
  };
  const CATEGORY = `category ${texts.name}`;
  const ours = (app) => {
    const opened = async (what, item) => {
      await app.place(what);
      await app.move(what);
      await rest(200);
      await app.click(what, 3);
      await app.place(item);
      await rest(300);
      await app.click(item);
      await app.place('tab-permissions');
      await rest(300);
    };
    const page = async (what, item) => { await opened(what, item); await app.click('tab-permissions'); await app.place('target @everyone'); await rest(500); };
    const it = {
      page,
      overview: () => opened('channel films', 'Edit Channel'),
      synced: () => page('channel general', 'Edit Channel'),
      channel: () => page('channel films', 'Edit Channel'),
      role: async () => { await it.channel(); await app.click('target Cooks'); },
      locked: async () => { await it.channel(); await app.click('target Admins'); },
      member: async () => { await it.channel(); await app.click(`target @${cid.name}`); for (let at = 0; at < 6; at += 1) await app.wheel('dialog', 12); },
      category: () => page(CATEGORY, 'Edit Category'),
    };
    return it;
  };
  // Where nothing's under it.
  const AWAY = [1000, 690];

  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await row('films').waitFor();
    // What comes with later pieces.
    await page.addStyleTag({ content: '.settings-tab:nth-child(3) { display: none !important; }' });
    await rest(600);
    for (const [what, open] of Object.entries(theirs)) {
      await open();
      await page.mouse.move(...AWAY);
      await rest(450);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      await page.keyboard.press('Escape');
      await rest(250);
    }
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':87', theme: themes[0] }, async (first, { between, mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ben.name);
    await app.click('password');
    await app.type(ben.password);
    await app.key('Return');
    const goes = async () => {
      await app.click('guild Club');
      await app.place('channel general');
      await rest(400);
      await app.click('channel general');
      await rest(400);
    };
    const seen = async (theme) => {
      await goes();
      const ways = ours(app);
      for (const what of Object.keys(theirs)) {
        await ways[what]();
        await app.move([AWAY[0], AWAY[1] + 32]);
        await rest(400);
        await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
        await app.key('Escape');
        await rest(300);
      }
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const what of Object.keys(theirs)) {
          const [native, now] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${DIALOG.width}x${DIALOG.height}+${DIALOG.x}+${DIALOG.y + 32}`, '+repage', native]);
          execFileSync('mogrify', ['-crop', `${DIALOG.width}x${DIALOG.height}+${DIALOG.x}+${DIALOG.y}`, '+repage', now]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, now, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    await goes();
    const ways = ours(app);
    const of = (all, kind, id) => { const it = all.find((one) => one.target_type === kind && one.target_id === id); return it ? [it.allow, it.deny] : null; };
    const becomes = (what, ask, kind, id, wanted) => until(what, async () => JSON.stringify(of(await ask(), kind, id)) === JSON.stringify(wanted));
    const ofFilms = () => own(films);

    await ways.channel();
    check(app.has('not-synced') && app.has('sync-now'), 'it is not as its category');
    // Two at once: neither is lost.
    await app.click('target Cooks');
    await rest(200);
    await app.click('inherit addReactions');
    await app.click('deny viewChannel');
    await becomes('both are there', ofFilms, 'role', cooks, [SEND, VIEW]);
    await app.click('allow manageMessages');
    await app.click('target Admins');
    await rest(200);
    await app.click('deny sendMessages');
    await rest(800);
    check(JSON.stringify(of(await ofFilms(), 'role', cooks)) === JSON.stringify([SEND, VIEW]), 'not what they may not themselves');
    check(JSON.stringify(of(await ofFilms(), 'role', admins)) === JSON.stringify([SEND, 0]), 'nor a role above theirs');
    ok('a role may do something else there');

    await app.click('add-target');
    await app.place('Bakers');
    check(!app.has('Cooks') && !app.has('Admins') && !app.has(`@${cid.name}`), 'only those who are not there yet, and not above theirs');
    await rest(300);
    await app.click(`@${ann.name}`);
    await app.place(`target @${ann.name}`);
    await app.click('allow sendMessages');
    await rest(1200);
    check(app.has('trouble') && of(await ofFilms(), 'member', ann.id) === null, 'the server refuses the owner');
    await app.click(`target @${cid.name}`);
    await rest(200);
    await app.click('inherit sendMessages');
    await app.gone(`target @${cid.name}`);
    await becomes('nothing is said of them', ofFilms, 'member', cid.id, null);
    ok('somebody is added and taken off, and a refusal is said');

    await app.click('done');
    await app.gone('dialog');
    await sets('role', admins, 0, 0);
    await sets('role', cooks, SEND, 0);
    // For ben to see it still once it's private.
    await anns('PUT', `guilds/${guild}/categories/${texts.id}/overrides/member/${ben.id}`, { allow: VIEW, deny: 0 });
    await ways.channel();
    await app.click('sync-now');
    await app.place('synced');
    await until('it is as its category', async () => (await ofFilms()).length === (await ofCategory()).length);
    await app.click('private');
    await becomes('only some see it', ofFilms, 'role', everyone.id, [0, VIEW]);
    await app.place('not-synced');
    await rest(300);
    await app.click('sync-now');
    await app.place('synced');
    await becomes('everybody does', ofFilms, 'role', everyone.id, null);
    ok('in step with its category again');

    // Closed at once, it's still done.
    await app.click('target @everyone');
    await app.click('deny addReactions');
    await app.key('Escape');
    await app.gone('dialog');
    await becomes('it is sent all the same', ofFilms, 'role', everyone.id, [0, REACT]);
    ok('what was pressed last is not lost');

    await ways.category();
    await app.click('deny sendMessages');
    await app.place('followed');
    await becomes('its channel follows', () => own(general.id), 'role', everyone.id, [0, SEND]);
    await becomes('one with its own does not', ofFilms, 'role', everyone.id, [0, REACT]);
    ok("a category's go to the channels in step with it");
    await app.click('tab-overview');
    await app.place('category-name');
    await app.place('confirm');
    ok('and back to its name');

    await app.click('tab-permissions');
    await app.place('target @everyone');
    await rest(300);
    await between.close();
    await app.click('deny addReactions');
    await rest(1000);
    for (let at = 0; at < 6; at += 1) await app.wheel('dialog', 12);
    await app.place('trouble');
    await app.picture(join(out, 'offline.png'), { moves: true });
    ok('without the server it says so');
  });
} finally {
  await today.close();
}
