// Making, changing and copying channels and categories, beside today's app. Needs cargo build -p voicaw-app -p voicaw-decoder
// --features voicaw-app/drive
//   node compare/channel-dialogs.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { mkdirSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-channel-dialogs-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const LIST = { x: 72, y: 0, width: 460, height: HEIGHT - 60 };
const DIALOG = { x: 300, y: 0, width: 500, height: HEIGHT };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
/** As if there were two places for voice. */
const REGIONS = [{ id: 1, name: 'Amsterdam', flag: '🇳🇱', default: true }, { id: 2, name: 'Frankfurt', flag: '🇩🇪', default: false }];
/** Of ann's, what she can't do in the last part. */
let isLimited = false;
const change = (path, said) => {
  if (path.endsWith('/voice/regions')) said.splice(0, said.length, ...REGIONS);
  if (isLimited && said?.my_permissions != null && /\/guilds\/\d+$/.test(path)) {
    said.my_permissions &= ~((1 << 4) | (1 << 10));
    // Nor their webhooks (webhooks.mjs has those who may only do that).
    for (const channel of said.channels) channel.my_permissions &= ~(1 << 16);
  }
};
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const ann = await signUp(today.browser, 'ann');
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const { id: guild } = await anns('POST', 'guilds', { name: 'Club' });
  const layout = () => anns('GET', `guilds/${guild}`);
  const { channels: [general], categories: [texts] } = await layout();
  const adds = async (name, more) => (await anns('POST', `guilds/${guild}/channels`, { name, categoryId: texts.id, ...more })).id;
  await adds('film-club', { topic: 'Films, old and new', nsfw: true });
  await adds('lounge', { type: 'voice', userLimit: 5, bitrate: 128000 });
  for (const [name, color] of [['Cooks', 0xe67e22], ['Mods', null]]) {
    const { id } = await anns('POST', `guilds/${guild}/roles`, { name });
    if (color) await anns('PATCH', `guilds/${guild}/roles/${id}`, { color });
  }
  ok('a guild with some channels');

  await page.route('**/api/voice/regions', (route) => route.fulfill({ json: REGIONS }));
  /** What's opened for each picture, in today's app and in this one, and what of it is compared. */
  const row = (name) => page.locator('.guild-channel', { hasText: name });
  const header = page.locator('.guild-category-header').first();
  const menu = async (over, item) => { await over.click({ button: 'right' }); await page.click(`[role="menuitem"]:has-text("${item}")`); };
  const dialog = page.locator('.vc-dialog');
  const kind = (name) => page.click(`.channel-type-choice label:has-text("${name}")`);
  const theirs = {
    list: () => row('film-club').hover(),
    category: () => header.hover(),
    'channel-menu': () => row('film-club').click({ button: 'right' }),
    'category-menu': () => header.click({ button: 'right' }),
    'new': async () => { await header.hover(); await header.locator('button').nth(2).click(); },
    voice: async () => { await theirs.new(); await kind('Voice'); await page.waitForSelector('#channel-region'); await page.locator('.vc-dialog-body').evaluate((it) => { it.scrollTop = 0; }); },
    'voice-end': async () => { await theirs.voice(); await page.locator('.vc-dialog-body').evaluate((it) => { it.scrollTop = 9999; }); },
    'private': async () => {
      await theirs.new();
      await page.fill('#channel-name', 'Late Films');
      await kind('Documents');
      await page.click('.private-toggle input');
      await page.click('.private-roles label:has-text("Cooks") input');
      await page.locator('.vc-dialog-body').evaluate((it) => { it.scrollTop = 9999; });
    },
    edit: () => menu(row('film-club'), 'Edit Channel'),
    'delete': async () => { await theirs.edit(); await dialog.locator('text="Delete channel"').click(); },
    copy: () => menu(row('film-club'), 'Duplicate Channel'),
    'new-category': async () => {
      await page.locator('.guild-channel-list').click({ button: 'right', position: { x: 100, y: 430 } });
      await page.click('[role="menuitem"]:has-text("Create Category")');
      await page.click('.private-toggle input');
    },
    'edit-category': () => menu(header, 'Edit Category'),
  };
  const [CHANNEL, CATEGORY] = ['channel film-club', `category ${texts.name}`];
  const ours = (app) => {
    const over = async (what) => { await app.place(what); await app.move(what); await rest(200); };
    const menu = async (what, item) => { await over(what); await app.click(what, 3); await app.place(item); await rest(300); await app.click(item); await app.place('dialog'); };
    const down = async () => { for (let at = 0; at < 6; at += 1) await app.wheel('dialog', 12); };
    const it = {
      list: () => over(CHANNEL),
      category: () => over(CATEGORY),
      'channel-menu': async () => { await over(CHANNEL); await app.click(CHANNEL, 3); await app.place('Edit Channel'); },
      'category-menu': async () => { await over(CATEGORY); await app.click(CATEGORY, 3); await app.place('Edit Category'); },
      'new': async () => { await over(CATEGORY); await app.click(`add to ${texts.name}`); await app.place('channel-name'); await rest(300); },
      voice: async () => { await it.new(); await app.click('kind Voice'); await app.place('region Frankfurt'); },
      'voice-end': async () => { await it.voice(); await down(); },
      'private': async () => {
        await it.new();
        await app.type('Late Films');
        await app.click('kind Documents');
        await down();
        await rest(300);
        await app.click('private');
        await down();
        await rest(300);
        await app.click('role Cooks');
      },
      edit: () => menu(CHANNEL, 'Edit Channel'),
      'delete': async () => { await it.edit(); await app.click('delete'); await app.place('delete-now'); },
      copy: () => menu(CHANNEL, 'Duplicate Channel'),
      'new-category': async () => {
        await app.click([200, 520], 3);
        await app.place('Create Category');
        await rest(300);
        await app.click('Create Category');
        await app.place('private');
        await rest(300);
        await app.click('private');
      },
      'edit-category': () => menu(CATEGORY, 'Edit Category'),
      menu,
      over,
    };
    return it;
  };
  const isDialog = (what) => !['list', 'category', 'channel-menu', 'category-menu'].includes(what);
  // Where nothing's under it.
  const AWAY = [900, 690];

  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await row('film-club').waitFor();
    // What comes with later pieces.
    await page.addStyleTag({ content: '.guild-events-button, .guild-channel-chat-button { display: none !important; }' });
    await rest(600);
    for (const [what, open] of Object.entries(theirs)) {
      await open();
      if (isDialog(what)) await page.mouse.move(...AWAY);
      await rest(450);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      await page.keyboard.press('Escape');
      await rest(250);
    }
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':87', theme: themes[0], change }, async (first, { between, mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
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
        if (isDialog(what)) await app.move([AWAY[0], AWAY[1] + 32]);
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
          const part = isDialog(what) ? DIALOG : LIST;
          execFileSync('mogrify', ['-crop', `${part.width}x${part.height}+${part.x}+${part.y + 32}`, '+repage', native]);
          execFileSync('mogrify', ['-crop', `${part.width}x${part.height}+${part.x}+${part.y}`, '+repage', now]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, now, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    await goes();
    let ways = ours(app);
    const named = async (name) => (await layout()).channels.find((it) => it.name === name);
    const comes = (name) => until(`the channel ${name}`, () => named(name));
    const fills = async (field, text) => { await app.click(field); await app.key('ctrl+a'); await app.type(text); };

    await ways.new();
    await app.type('Film Talk');
    await app.place('will-be');
    await fills('channel-topic', 'About films');
    await app.key('Return');
    await app.gone('dialog');
    await app.place('channel film-talk');
    const made = await comes('film-talk');
    check(made.category_id === texts.id && made.topic === 'About films' && !made.private && !made.nsfw, 'it is as it was filled in');
    // It's open, so its gear is there without the pointer.
    await app.move([700, 300]);
    await rest(400);
    ok('a channel made in a category, and opened');

    await app.click('settings of film-talk');
    await app.place('channel-name');
    await rest(300);
    await fills('channel-name', 'Films');
    await app.click('nsfw');
    await app.click('category');
    await app.place('No category');
    await rest(300);
    await app.click('No category');
    await rest(300);
    await app.click('confirm');
    await app.gone('dialog');
    const changed = await comes('films');
    check(changed.id === made.id && changed.nsfw && changed.category_id == null && changed.topic === 'About films', 'only that is changed');
    await app.place('channel films');
    ok('and changed');

    // By the keyboard, from its name up to what kind it is.
    await app.click([200, 560], 3);
    await app.place('Create Channel');
    await rest(300);
    await app.click('Create Channel');
    await app.place('channel-name');
    await rest(300);
    await app.type('Late Talk');
    await app.key('shift+Tab');
    await app.key('Down');
    await app.place('region Frankfurt');
    await app.gone('channel-topic');
    await rest(400);
    await app.wheel('dialog', 2);
    await rest(500);
    // Its left end is nobody.
    const [left, top] = await app.place('user-limit');
    await app.click([Math.round(left) + 4, Math.round(top) + 8]);
    await app.key('Right');
    await app.key('Right');
    await app.key('Right');
    for (let at = 0; at < 6; at += 1) await app.wheel('dialog', 12);
    await rest(300);
    // There's no such place on the server.
    await app.click('region Frankfurt');
    await app.click('private');
    for (let at = 0; at < 6; at += 1) await app.wheel('dialog', 12);
    await rest(300);
    await app.click('role Mods');
    await app.click('confirm');
    await rest(1500);
    check(app.has('dialog'), 'it says why it could not');
    for (let at = 0; at < 6; at += 1) await app.wheel('dialog', 12);
    await rest(300);
    await app.picture(join(out, 'refused.png'), { moves: true });
    await app.click('region Automatic');
    await app.click('confirm');
    await app.gone('dialog');
    const late = await comes('late-talk');
    check(late.type === 'voice' && late.private && late.user_limit === 3 && late.bitrate === 64000 && late.category_id == null, 'a voice channel for a few');
    ok('a private voice channel, after the server refused it once');

    await ways.menu('channel films', 'Duplicate Channel');
    await rest(300);
    await fills('copy-name', 'More Films');
    await app.click('confirm');
    await app.gone('dialog');
    const copy = await comes('more-films');
    check(copy.nsfw && copy.topic === 'About films' && copy.position === changed.position + 1, 'as the other, right below it');
    await app.place('settings of more-films');
    ok('a copy');

    await rest(300);
    await app.click('settings of more-films');
    await app.place('delete');
    await rest(300);
    await app.click('delete');
    await app.click('keep');
    await app.place('confirm');
    await app.click('delete');
    await app.place('delete-now');
    await rest(300);
    await app.click('delete-now');
    await app.gone('dialog');
    await app.gone('channel more-films');
    check(!await named('more-films'), 'it is gone');
    ok('deleted, once they were sure');

    await app.click([200, 560], 3);
    await app.place('Create Category');
    await rest(300);
    await app.click('Create Category');
    await app.place('category-name');
    await rest(300);
    await app.type('Evenings');
    await app.click('private');
    await rest(300);
    await app.click('role Cooks');
    await app.key('Tab');
    await app.click('confirm');
    await app.gone('dialog');
    await app.place('category Evenings');
    const section = async (name) => (await layout()).categories.find((it) => it.name === name);
    check((await section('Evenings')).private, 'not everybody sees it');
    await ways.menu('category Evenings', 'Edit Category');
    await rest(300);
    await fills('category-name', 'Nights');
    await app.key('Return');
    await app.gone('dialog');
    await app.place('category Nights');
    await ways.over('category Nights');
    await app.click('settings of Nights');
    await app.place('delete');
    await rest(300);
    await app.click('delete');
    await app.gone('dialog');
    await app.gone('category Nights');
    check(!await section('Nights'), 'it is gone');
    ok('a category made, renamed and deleted');

    // Deleted somewhere else while it's being changed.
    await ways.menu('channel films', 'Edit Channel');
    await anns('DELETE', `guilds/${guild}/channels/${made.id}`);
    await app.gone('dialog');
    ok('a dialog closes with its channel');

    isLimited = true;
    app = await start();
    ways = ours(app);
    await goes();
    await ways.over(CHANNEL);
    check(!app.has('settings of film-club') && !app.has('settings of general') && !app.has(`add to ${texts.name}`), 'there is nothing to change them with');
    await app.click(CHANNEL, 3);
    await app.place('Copy Link');
    check(!app.has('Edit Channel') && !app.has('Duplicate Channel') && !app.has('Delete Channel'), 'nor in the menu');
    ok('not for those who may not');
    isLimited = false;
    app = await start();
    ways = ours(app);
    await goes();

    await ways.new();
    await app.type('nowhere');
    await between.close();
    await app.click('confirm');
    await rest(1500);
    check(app.has('dialog'), 'it says that it could not');
    await app.picture(join(out, 'offline.png'), { moves: true });
    ok('without the server it says so');
  });
} finally {
  await today.close();
}
