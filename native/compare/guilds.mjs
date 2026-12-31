// The guilds on the rail, in folders and not, with what's unread and who's talking, and the title bar's picture, beside today's
// app. Needs cargo build -p voicaw-app --features drive
//   node compare/guilds.mjs <folder for pictures> [themes, or all] [--pictures]
// --pictures: only those, not what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-guilds-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => one !== '--pictures');
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const RAIL = { x: 0, y: 0, width: 72, height: HEIGHT };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const { fakeMicArgs, signUp } = await import('../../e2e/helpers.mjs');
const today = await startToday(fakeMicArgs());

const asked = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/${path}`, { method, headers: { 'Content-Type': 'application/json', 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid }, body: body && JSON.stringify(body) });
  if (!answer.ok) throw new Error(`${path}: ${answer.status} ${await answer.text()}`);
  return answer.json().catch(() => null);
}, [method, path, body]);
/** One colour with another's corner. */
const pictured = (page, guild, colour) => page.evaluate(async ([guild, colour]) => {
  const canvas = Object.assign(document.createElement('canvas'), { width: 128, height: 128 });
  const pen = canvas.getContext('2d');
  pen.fillStyle = colour;
  pen.fillRect(0, 0, 128, 128);
  pen.fillStyle = 'white';
  pen.fillRect(0, 0, 64, 64);
  const file = await new Promise((done) => { canvas.toBlob(done, 'image/png'); });
  const headers = { 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid };
  const { url } = await (await fetch(`/api/upload_guild_icon?guildId=${guild}&type=${encodeURIComponent(file.type)}&size=${file.size}`, { headers })).json();
  if (!(await fetch(url, { method: 'PUT', headers: { 'Content-Type': file.type }, body: file })).ok) throw new Error('No picture');
  const done = await fetch(`/api/guilds/${guild}`, { method: 'PATCH', headers: { ...headers, 'Content-Type': 'application/json' }, body: '{"iconUploaded":true}' });
  if (!done.ok) throw new Error(await done.text());
}, [guild, colour]);

try {
  const [ann, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  const guilds = {};
  for (const name of ['Alpha', 'Beta News', 'Gamma', 'Delta Two Three', 'Epsilon', 'Zeta', 'Eta', 'Theta', 'Iota']) {
    const { id } = await asked(ben.page, 'POST', 'guilds', { name });
    const { code } = await asked(ben.page, 'POST', `guilds/${id}/invites`, {});
    await asked(page, 'POST', `invites/${code}`);
    if (['Alpha', 'Zeta'].includes(name)) await asked(cat.page, 'POST', `invites/${code}`);
    const { channels } = await asked(ben.page, 'GET', `guilds/${id}`);
    guilds[name] = { id, text: channels.find((it) => it.type === 'text').id };
  }
  const says = (name, content) => asked(ben.page, 'POST', `channels/${guilds[name].text}/messages`, { content });
  const calls = (name, times) => Promise.all(Array.from({ length: times }, () => says(name, `<@${ann.id}> look`)));
  await pictured(ben.page, guilds.Alpha.id, '#2f7ed8');
  await pictured(ben.page, guilds.Gamma.id, '#d87a2f');
  await pictured(ben.page, guilds.Eta.id, '#3fa35b');
  const ids = Object.values(guilds).map((it) => it.id);
  const [, , gamma, delta, epsilon, zeta, eta, theta, iota] = ids;
  const FOLDERS = [
    { id: 11, name: 'Work', color: 0xe74c3c, guildIds: [gamma, delta, epsilon] },
    { id: 12, name: null, color: null, guildIds: [zeta, eta] },
    { id: 13, name: null, color: null, guildIds: [theta, iota] },
  ];
  await asked(page, 'PUT', 'guilds-order', { guildIds: ids, folders: FOLDERS });
  await says('Alpha', 'Something new');
  await calls('Beta News', 1);
  await calls('Gamma', 2);
  await calls('Epsilon', 1);
  await calls('Eta', 100);
  await asked(page, 'PUT', `guilds/${theta}/mute`, { duration: null });
  await says('Theta', 'Nobody hears this');
  const joins = async (one, name) => {
    const { id } = await asked(ben.page, 'POST', `guilds/${guilds[name].id}/channels`, { name: 'Lounge', type: 'voice' });
    await one.page.goto(`${WEB}/guild/${guilds[name].id}/${id}`);
    await one.page.click('.voice-view-join', { timeout: 20000 });
    await one.page.waitForSelector('.voice-bar-status.connected', { timeout: 20000 });
  };
  await Promise.all([joins(ben, 'Beta News'), joins(cat, 'Zeta')]);
  ok('guilds, folders, and what was said there');

  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  const drawn = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); localStorage.setItem('openGuildFolders', '[12]'); }, theme);
    await page.goto(`${WEB}/dm/friends`);
    // Making one isn't there yet.
    await page.addStyleTag({ content: '.nav-item:has(.rail-add) { display: none !important; }' });
    await page.waitForSelector('.rail-guild[aria-label="Eta"]');
    await page.waitForSelector('.nav-item:has([aria-label="Beta News"]) .rail-voice-badge');
    await page.mouse.move(900, 5);
    await rest(900);
    await page.screenshot({ path: join(out, `rail-${theme}-today.png`), clip: RAIL });
    await page.hover('.rail-guild[aria-label="Alpha"]');
    await rest(400);
    await page.screenshot({ path: join(out, `under-${theme}-today.png`), clip: RAIL });
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96', theme: themes[0] }, async (app, { mine, start }) => {
    mine.wear(themes[0], { open_folders: [12] });
    app = await start();
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const seen = async (theme) => {
      await app.place('guild Eta');
      // It starts in the guild that was open last.
      await app.click('bird');
      await app.click('row Friends');
      await app.move([900, 40]);
      await rest(1500);
      await app.picture(join(out, `rail-${theme}-native.png`));
      await app.move('guild Alpha');
      await rest(400);
      await app.picture(join(out, `under-${theme}-native.png`));
      // Today's bar is only in its desktop app: to be looked at.
      await app.click('guild Alpha');
      await app.move([900, 300]);
      await rest(500);
      await app.picture(join(out, `open-${theme}-native.png`));
      await app.click('bird');
    };
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme, { open_folders: [12] }); app = await start(); }
      await Promise.all([drawn(theme), seen(theme)]);
      for (const what of ['rail', 'under']) {
        const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
        execFileSync('mogrify', ['-crop', `${RAIL.width}x${RAIL.height}+0+32`, '+repage', native]);
        console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (process.argv.includes('--pictures')) return;

    // Folders open and close, and stay so.
    await app.gone('guild Gamma');
    await app.click('folder Work');
    await app.place('guild Gamma');
    await app.click('folder Zeta, Eta');
    await app.gone('guild Eta');
    app = await start();
    await app.place('guild Gamma');
    if (app.has('guild Eta')) throw new Error('Not so: closed is closed');
    ok('folders open and close, also for the next time');

    // What others do is seen at once.
    await app.gone('speaker of Alpha');
    await joins(cat, 'Alpha');
    await app.place('speaker of Alpha');
    await calls('Alpha', 1);
    await app.place('mentions of Alpha');
    await cat.page.close();
    await app.gone('speaker of Alpha');
    ok('somebody talks, says something to us, and is gone');
    await asked(ben.page, 'PATCH', `guilds/${guilds.Alpha.id}`, { name: 'Alphabet' });
    await app.place('guild Alphabet');
    await asked(page, 'PUT', 'guilds-order', { guildIds: ids, folders: [] });
    await app.gone('folder Work');
    await app.place('guild Eta');
    ok('another name, and no folders any more');

    // The one that's open goes, with its page.
    await app.click('guild Alphabet');
    await until('its page', () => app.has('title Alphabet'));
    await asked(ben.page, 'DELETE', `guilds/${guilds.Alpha.id}/members/${ann.id}`);
    await app.gone('guild Alphabet');
    await app.place('row Friends');
    ok('put out of the one that was open, they are with their friends');
    // Gone while the app was closed.
    await app.click('guild Beta News');
    await until('its page', () => app.has('title Beta News'));
    await rest(1000);
    await asked(ben.page, 'DELETE', `guilds/${guilds['Beta News'].id}`);
    app = await start();
    await app.place('row Friends');
    if (app.has('guild Beta News')) throw new Error('Not so: it is gone');
    ok('one that went while the app was closed is not opened again');
  });
} finally {
  await today.close();
}
