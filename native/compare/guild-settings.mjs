// Guild Settings: its list, Overview, Invites, Bans and Delete guild, beside today's app. Needs cargo build -p voicaw-app
// -p voicaw-decoder --features voicaw-app/drive
//   node compare/guild-settings.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { mkdirSync, mkdtempSync, readFileSync, statSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, clipboard, sideBySide, until } from './drive.mjs';
import { desktop, used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-guild-settings-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const DISPLAY = process.env.DRIVE_DISPLAY ?? ':87';
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const picture = join(out, 'picture.png');
execFileSync('convert', ['-size', '300x200', 'gradient:#e67e22-#2066a4', picture]);
const moving = join(out, 'moving.gif');
execFileSync('convert', ['-delay', '20', '-size', '300x200', 'xc:#e67e22', 'xc:#2066a4', 'xc:#2ecc71', '-loop', '0', moving]);
const notes = join(out, 'notes.txt');
execFileSync('cp', [new URL('guild-settings.mjs', import.meta.url).pathname, notes]);
/** Pages that come with later pieces, and what's over them. */
const LATER = ['Roles', 'Emoji', 'Soundboard', 'Levels', 'Watch Together', 'Import', 'Emoji and sounds', 'Features'];
/** What they may do, if not everything. */
let only = null;
const change = (path, said) => {
  if (only == null || !/\/guilds(\/\d+)?$/.test(path)) return;
  for (const it of [said].flat()) {
    if (it?.owner != null) it.owner = 0;
    if (it?.my_permissions != null) it.my_permissions = only;
  }
};
const today = await startToday();
const portal = await desktop();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild } = await anns('POST', 'guilds', { name: 'Club' });
  const layout = () => anns('GET', `guilds/${guild}`);
  const { channels: [general], categories: [texts] } = await layout();
  const films = (await anns('POST', `guilds/${guild}/channels`, { name: 'films', categoryId: texts.id })).id;
  await anns('POST', `guilds/${guild}/invites`, { maxAge: 604800, maxUses: 10 });
  const { code } = await anns('POST', `guilds/${guild}/invites`, { unique: true });
  await bens('POST', `invites/${code}`);
  const him = (await anns('GET', `guilds/${guild}/members`)).find((it) => it.username === ben.name).id;
  const bans = () => anns('GET', `guilds/${guild}/bans`);
  const ban = () => anns('PUT', `guilds/${guild}/bans/${him}`);
  await ban();
  await anns('PUT', `guilds/${guild}/vanity-url`, { code: `films-${him}` });
  await anns('PATCH', `guilds/${guild}`, { joinLog: { channelId: films } });
  const gives = async () => {
    const { url } = await anns('GET', `upload_guild_icon?guildId=${guild}&type=image/png&size=${statSync(picture).size}`);
    await fetch(url, { method: 'PUT', headers: { 'Content-Type': 'image/png' }, body: readFileSync(picture) });
    await anns('PATCH', `guilds/${guild}`, { iconUploaded: true });
  };
  ok('a guild with invites and a ban');

  /** What's opened for each picture. */
  const PAGES = { overview: 'Overview', invites: 'Invites', bans: 'Bans', delete: 'Delete guild' };
  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.click('.guild-header-button');
    await page.click('.guild-menu-item:has-text("Guild Settings")');
    await page.waitForSelector('.guild-settings-dialog');
    await page.evaluate((later) => {
      for (const it of document.querySelectorAll('.guild-settings-nav .settings-nav-item, .guild-settings-nav .settings-nav-category')) {
        if (later.includes(it.textContent)) it.style.display = 'none';
      }
    }, LATER);
    for (const [what, name] of Object.entries(PAGES)) {
      await page.click(`.guild-settings-nav .settings-nav-item:text-is("${name}")`);
      await page.mouse.move(1080, 700);
      await rest(500);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
    }
    await page.click('.guild-settings-nav .settings-nav-item:text-is("Overview")');
    await page.click('.guild-settings-join-log input[type=checkbox], .guild-settings-page input[type=checkbox]');
    await page.mouse.move(1080, 700);
    await rest(600);
    await page.screenshot({ path: join(out, `saved-${theme}-today.png`) });
  };

  await used(out, { display: DISPLAY, theme: themes[0], change, bus: portal.address }, async (first, { between, mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const opens = async () => {
      await app.click('guild-head');
      await app.place('Guild Settings');
      await rest(300);
      await app.click('Guild Settings');
      await app.place('dialog');
      await rest(300);
    };
    const goes = async () => {
      await app.click('guild Club');
      await app.place('channel general');
      await rest(400);
      await opens();
    };
    const turns = async (name) => { await app.click(`settings ${name}`); await rest(400); };
    const seen = async (theme) => {
      await goes();
      for (const [what, name] of Object.entries(PAGES)) {
        await turns(name);
        await app.move([1080, 732]);
        await rest(500);
        await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
      }
      await turns('Overview');
      await app.click('says-who-left');
      await app.move([1080, 732]);
      await rest(600);
      await app.picture(join(out, `saved-${theme}-native.png`), { moves: true });
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
        // With a picture from the second one on.
        if (theme === themes[1]) await gives();
        await drawn(theme);
        await anns('PATCH', `guilds/${guild}`, { joinLog: { leaves: false } });
        await seen(theme);
        await anns('PATCH', `guilds/${guild}`, { joinLog: { leaves: false } });
        for (const what of [...Object.keys(PAGES), 'saved']) {
          const [native, now] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+32`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, now, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    if (process.argv.includes('--acting')) await goes(); else await turns('Overview');
    const fills = async (field, text) => { await app.click(field); await app.key('ctrl+a'); await app.type(text); };
    const comes = (what, is) => until(what, async () => is(await layout()));

    await fills('guild-name', '   ');
    await app.key('Return');
    await app.gone('settings-done');
    await fills('guild-name', ' Film Club ');
    await app.key('Return');
    await app.place('settings-done');
    await app.place('guild Film Club');
    check((await layout()).name === 'Film Club', 'it is called that');
    ok('renamed, by everybody');

    portal.answer(notes);
    await app.click('guild-picture');
    await app.place('trouble');
    const picks = async (file) => {
      const before = (await layout()).icon_version ?? 0;
      portal.answer(file);
      await app.click('guild-picture');
      await app.place('apply-crop');
      await rest(600);
      await app.click('apply-crop');
      await app.gone('crop-frame');
      await comes('another picture', (it) => (it.icon_version ?? 0) > before);
      await app.place('no-guild-icon');
      await rest(500);
    };
    await picks(picture);
    check(!app.has('trouble'), 'that is over');
    await app.picture(join(out, 'pictured.png'), { moves: true });
    await picks(moving);
    await app.click('no-guild-icon');
    await app.gone('no-guild-icon');
    await comes('no picture', (it) => !it.icon_version);
    ok('its picture is set, moves, and goes');

    await rest(600);
    await app.click('join-channel');
    await app.place('#general');
    await rest(300);
    await app.click('#general');
    await comes('the other channel', (it) => it.join_log.channel_id === general.id);
    await app.click('says-who-left');
    await comes('who left, too', (it) => it.join_log.leaves);
    await rest(300);
    await app.click('join-channel');
    await app.place('Off');
    await rest(300);
    await app.click('Off');
    await comes('nowhere', (it) => it.join_log.channel_id == null);
    await rest(400);
    await app.click('says-who-left');
    await rest(500);
    check((await layout()).join_log.leaves, 'nothing to say it in, nothing changes');
    // Somebody else changes it.
    await anns('PATCH', `guilds/${guild}`, { joinLog: { channelId: films, leaves: false } });
    await rest(600);
    await app.picture(join(out, 'joins.png'), { moves: true });
    ok('where it says who joined');

    await turns('Invites');
    await fills('own-code', ` Club-${him} `);
    await app.click('save-own-link');
    await app.place('settings-done');
    const own = () => anns('GET', `guilds/${guild}/vanity-url`);
    check((await own()).code === `club-${him}`, 'small letters, no room around them');
    await app.click('copy-own-link');
    await until('the link copied', async () => clipboard(DISPLAY).endsWith(`/invite/club-${him}`));
    await fills('own-code', 'a b');
    await app.key('Return');
    await app.place('trouble');
    check((await own()).code === `club-${him}`, 'it is as it was');
    await app.click('no-own-link');
    await app.gone('own-link');
    check((await own()).code == null, 'it is gone');
    ok('a link of its own, set, copied, refused and removed');
    await app.click(`revoke ${code}`);
    await app.gone(`invite ${code}`);
    check((await anns('GET', `guilds/${guild}/invites`)).every((it) => it.code !== code), 'it does not work any more');
    ok('an invite taken back');

    await turns('Bans');
    await app.click(`unban ${ben.name}`);
    await app.gone(`banned ${ben.name}`);
    check((await bans()).length === 0, 'they may come back');
    ok('a ban taken back');

    // What they may do changes while it's open.
    const again = async (may) => { only = may; await between.close(); await rest(300); await between.open(); };
    await again(1 << 9);
    await app.gone('settings Overview');
    await app.gone('settings Delete guild');
    await app.place('settings Bans');
    await anns('PUT', `guilds/${guild}/vanity-url`, { code: `films-${him}` });
    await again(1 << 6);
    await app.gone('settings Bans');
    await turns('Invites');
    await app.place('own-link');
    check(!app.has('own-code') && !app.has('no-own-link'), 'only its owner changes it');
    await app.picture(join(out, 'not-owner.png'), { moves: true });
    await again(0);
    await app.gone('settings Invites');
    await app.place('settings-none');
    await app.picture(join(out, 'none.png'), { moves: true });
    await again(null);
    await app.place('settings Overview');
    ok('only the pages they may open');

    const long = 'Supercalifragilisticexpialidocious'.repeat(3).slice(0, 100);
    await anns('PATCH', `guilds/${guild}`, { name: long });
    await rest(600);
    await app.picture(join(out, 'long.png'), { moves: true });
    await anns('PATCH', `guilds/${guild}`, { name: 'Club' });
    await rest(600);

    // From the rail.
    await app.key('Escape');
    await app.gone('dialog');
    await app.click('guild Club', 3);
    await app.place('Guild Settings');
    await rest(300);
    await app.click('Guild Settings');
    await app.place('guild-name');
    await turns('Delete guild');
    await fills('delete-name', 'club');
    await app.click('delete-guild');
    await rest(700);
    check((await layout()).name === 'Club', 'not its name, so it stays');
    await fills('delete-name', 'Club');
    await app.click('delete-guild');
    await app.gone('dialog');
    await app.gone('guild Club');
    check(!(await anns('GET', 'guilds')).some((it) => it.id === guild), 'it is gone');
    ok('deleted, once its name was typed');
  });
} finally {
  await portal.close();
  await today.close();
}
