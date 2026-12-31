// What's done with guilds on the rail: their menus and dialogs, making, joining and leaving one, and dragging them, beside
// today's app. Needs cargo build -p voicaw-app --features drive
//   node compare/rail.mjs <folder for pictures> [themes, or all] [--pictures]
// --pictures: only those, not what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, clipboard, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-rail-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => one !== '--pictures');
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const RAIL = { x: 0, y: 0, width: 72, height: HEIGHT };
const MENU = { x: 0, y: 0, width: 640, height: HEIGHT };
const DIALOG = { x: 300, y: 120, width: 500, height: 480 };
/** Of the window under its title bar, what's compared. */
const PARTS = { menu: MENU, levels: MENU, folder: MENU, settings: DIALOG, add: DIALOG, invite: DIALOG, over: RAIL, between: RAIL, onto: RAIL };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const { signUp } = await import('../../e2e/helpers.mjs');
const today = await startToday();

try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  const guilds = {};
  for (const name of ['Alpha', 'Beta', 'Gamma', 'Delta', 'Epsilon']) {
    const { id } = await asked(ben.page, 'POST', 'guilds', { name });
    const { code } = await asked(ben.page, 'POST', `guilds/${id}/invites`, {});
    await asked(page, 'POST', `invites/${code}`);
    const { channels } = await asked(ben.page, 'GET', `guilds/${id}`);
    guilds[name] = { id, text: channels.find((it) => it.type === 'text').id };
  }
  const ids = Object.values(guilds).map((it) => it.id);
  const says = (name, content) => asked(ben.page, 'POST', `channels/${guilds[name].text}/messages`, { content });
  await asked(page, 'PUT', 'guilds-order', { guildIds: ids, folders: [{ id: 11, name: 'Work', color: 0x123456, guildIds: ids.slice(3) }] });
  await says('Alpha', 'Something new');
  await says('Delta', 'And here');
  /** The rail: `Alpha Beta [Gamma Delta]`. */
  const rail = async () => {
    const [all, folders] = await Promise.all([asked(page, 'GET', 'guilds'), asked(page, 'GET', 'guild-folders')]);
    const seen = new Set();
    return all.flatMap(({ id, name }) => {
      const folder = folders.find((one) => one.guildIds.includes(id));
      if (!folder) return [name];
      if (seen.has(folder.id)) return [];
      seen.add(folder.id);
      return [`[${all.filter((one) => folder.guildIds.includes(one.id)).map((one) => one.name).join(' ')}]`];
    }).join(' ');
  };
  const becomes = async (what) => { await until(`the rail to be ${what}`, async () => await rail() === what).catch(async (error) => { throw new Error(`${error.message}: ${await rail()}`); }); };
  await becomes('Alpha Beta Gamma [Delta Epsilon]');
  ok('guilds and a folder');

  const icon = (name) => `.rail-guild[aria-label="${name}"]`;
  const FOLDER = '.rail-folder-icon';
  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  const drawn = async (theme) => {
    const shot = async (what) => { await rest(500); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PARTS[what] }); };
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); localStorage.setItem('openGuildFolders', '[]'); }, theme);
    await page.goto(`${WEB}/dm/friends`);
    await page.waitForSelector(icon('Gamma'));
    const right = async (what) => { await page.click(what, { button: 'right', position: { x: 24, y: 24 } }); await page.waitForSelector('[role="menuitem"]'); };
    const pick = (what) => page.click(`[role="menuitem"]:has-text("${what}")`);
    const closes = async () => { await page.keyboard.press('Escape'); await rest(300); };
    await right(icon('Alpha'));
    await page.mouse.move(900, 5);
    await shot('menu');
    await page.hover('[role="menuitem"]:has-text("Notification Settings")');
    await page.waitForSelector('text=All messages');
    await shot('levels');
    await closes();
    await closes();
    await right(FOLDER);
    await page.mouse.move(900, 5);
    await shot('folder');
    await pick('Folder Settings');
    await page.mouse.move(900, 5);
    await shot('settings');
    await closes();
    await page.click('.rail-add');
    await page.mouse.move(900, 5);
    await shot('add');
    await closes();
    await right(icon('Alpha'));
    await pick('Invite People');
    await page.waitForFunction(() => document.querySelector('#invite-link')?.value);
    await page.mouse.move(900, 5);
    await shot('invite');
    await closes();
    await page.hover('.rail-add');
    await shot('over');
    const at = async (name) => { const box = await page.locator(icon(name)).boundingBox(); return [box.x + 24, box.y + 24]; };
    const [x, y] = await at('Alpha');
    const [, there] = await at('Gamma');
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x, y + 20, { steps: 3 });
    await page.mouse.move(x, there + 20, { steps: 5 });
    await shot('between');
    await page.mouse.move(x, there + 4, { steps: 2 });
    await shot('onto');
    // Back where it was.
    await page.mouse.move(x, y, { steps: 3 });
    await page.mouse.up();
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':95', theme: themes[0] }, async (app, { mine, start }) => {
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const right = async (what) => {
      // It may still be moving.
      await app.place(what);
      await rest(300);
      const [x, y] = await app.place(what);
      await app.click([Math.round(x + 24), Math.round(y + 24)], 3);
    };
    const middle = async (what) => { const [x, y, width, height] = await app.place(what); return [Math.round(x + width / 2), Math.round(y + height / 2)]; };
    const seen = async (theme) => {
      const shot = async (what) => { await rest(500); await app.picture(join(out, `${what}-${theme}-native.png`)); };
      const closes = async () => { await app.key('Escape'); await rest(300); };
      await app.place('guild Gamma');
      await app.click('row Friends');
      await right('guild Alpha');
      await app.place('Invite People');
      await app.move([900, 40]);
      await shot('menu');
      await app.move('Notification Settings');
      await app.place('All messages');
      await shot('levels');
      await closes();
      await closes();
      await right('folder Work');
      await app.place('Folder Settings');
      await app.move([900, 40]);
      await shot('folder');
      await app.click('Folder Settings');
      await app.place('folder-name');
      await app.move([900, 40]);
      await shot('settings');
      await closes();
      await app.click('add-guild');
      await app.place('guild-name');
      await app.move([900, 40]);
      await shot('add');
      await closes();
      await right('guild Alpha');
      await app.click('Invite People');
      await app.place('make-invite');
      await rest(700);
      await app.move([900, 40]);
      await shot('invite');
      await closes();
      await app.move('add-guild');
      await shot('over');
      const [x, y] = await middle('guild Alpha');
      const [, there] = await middle('guild Gamma');
      await app.grab([x, y]);
      await app.move([x, y + 20]);
      await app.move([x, there + 20]);
      await shot('between');
      await app.move([x, there + 4]);
      await shot('onto');
      await app.move([x, y]);
      await app.drop();
    };
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      await Promise.all([drawn(theme), seen(theme)]);
      for (const [what, part] of Object.entries(PARTS)) {
        const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
        execFileSync('mogrify', ['-crop', `${part.width}x${part.height}+${part.x}+${part.y + 32}`, '+repage', native]);
        console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      }
    }
    if (process.argv.includes('--pictures')) return;

    const pick = async (what, ...items) => {
      await right(what);
      for (const item of items) { await app.place(item); await rest(200); await app.click(item); }
      await app.gone(items.at(-1));
    };
    const copied = (what) => until(`${what} to be copied`, () => { try { return clipboard(app.display) === what; } catch { return false; } });
    const mutes = async () => (await asked(page, 'GET', 'guild-mutes')).map((it) => it.guild_id);
    await pick('guild Alpha', 'Mark As Read');
    await until('the server to know', async () => !(await asked(page, 'GET', 'guild-unread')).some((it) => it.guild_id === guilds.Alpha.id));
    await pick('folder Work', 'Mark Folder As Read');
    await until('the server to know', async () => !(await asked(page, 'GET', 'guild-unread')).length);
    await pick('guild Beta', 'Mute Guild', 'For 3 hours');
    if ((await mutes()).join() !== String(guilds.Beta.id)) throw new Error('Not so: muted');
    await pick('guild Beta', 'Unmute Guild');
    if ((await mutes()).length) throw new Error('Not so: not muted any more');
    await pick('guild Beta', 'Notification Settings', 'All messages');
    if ((await asked(page, 'GET', `guilds/${guilds.Beta.id}`)).my_notify_level !== 'all') throw new Error('Not so: told of all of it');
    await pick('guild Beta', 'Copy Guild ID');
    await copied(String(guilds.Beta.id));
    await pick('guild Beta', 'Copy Link');
    await until('the link', () => clipboard(app.display).endsWith(`/guild/${guilds.Beta.id}`));
    ok('read, muted and not any more, told of everything, copied');

    await right('folder Work');
    await app.click('Folder Settings');
    await app.place('folder-name');
    await app.type(' and play');
    await app.click('colour custom');
    await app.place('colour-square');
    await rest(300);
    // Today's is the browser's own: only to be looked at.
    await app.picture(join(out, 'picker.png'));
    await app.click('colour-code');
    await app.key('ctrl+a');
    await app.type('#00ff80');
    await app.click('confirm');
    await app.gone('dialog');
    await app.place('folder Work and play');
    const [folder] = await asked(page, 'GET', 'guild-folders');
    if (folder.name !== 'Work and play' || folder.color !== 0x00ff80) throw new Error(`Not so: ${JSON.stringify(folder)}`);
    ok('a folder has another name, and a colour of its own');

    // Taken apart on another device: what's about it goes.
    const items = () => asked(page, 'GET', 'guild-folders');
    const saves = (folders) => asked(page, 'PUT', 'guilds-order', { guildIds: ids, folders });
    const before = (await items()).map(({ id, name, color, guildIds }) => ({ id, name, color, guildIds }));
    for (const isDialog of [false, true]) {
      await right('folder Work and play');
      await app.place('Folder Settings');
      if (isDialog) { await app.click('Folder Settings'); await app.place('folder-name'); }
      await saves([]);
      await app.gone(isDialog ? 'dialog' : 'Folder Settings');
      await saves(before);
      await app.place('folder Work and play');
    }
    ok("a folder that's gone closes its menu and its settings");

    const drag = async (what, to, by) => {
      const [x, y] = await middle(what);
      const [, there] = Array.isArray(to) ? to : await middle(to);
      await app.grab([x, y]);
      await app.move([x, y + 12]);
      await app.move([x, there + by]);
      await rest(100);
      await app.drop();
      await rest(300);
    };
    await drag('guild Alpha', 'guild Beta', 20);
    await becomes('Beta Alpha Gamma [Delta Epsilon]');
    await drag('guild Gamma', 'guild Beta', 2);
    await becomes('[Beta Gamma] Alpha [Delta Epsilon]');
    await drag('guild Alpha', 'folder Work and play', 2);
    await becomes('[Beta Gamma] [Delta Epsilon Alpha]');
    await drag('folder Work and play', 'folder Beta, Gamma', -20);
    await becomes('[Delta Epsilon Alpha] [Beta Gamma]');
    if (app.has('guild Delta')) throw new Error('Not so: a folder that was dropped is still closed');
    await app.click('folder Work and play');
    await app.place('guild Epsilon');
    await rest(300);
    await drag('guild Epsilon', 'add-guild', 0);
    await becomes('[Delta Alpha] [Beta Gamma] Epsilon');
    await pick('folder Beta, Gamma', 'Ungroup Folder');
    await becomes('[Delta Alpha] Beta Gamma Epsilon');
    ok('dragged beside, onto, into, out, a whole folder, and taken apart');

    await app.click('add-guild');
    await app.place('guild-name');
    await app.type('My own');
    await app.key('Return');
    await app.gone('dialog');
    await until('it to be open', () => app.has('title My own'));
    ok('made one, and it is open');
    const club = await asked(ben.page, 'POST', 'guilds', { name: 'Club' });
    const { code } = await asked(ben.page, 'POST', `guilds/${club.id}/invites`, {});
    await app.click('add-guild');
    await app.click('guild-invite');
    await app.type('not an invite');
    await app.click('join-guild');
    await app.place('trouble');
    await app.key('ctrl+a');
    await app.click('guild-invite');
    await app.key('ctrl+a');
    await app.type(`https://example.com/invite/${code}`);
    await app.click('join-guild');
    await app.gone('dialog');
    await until('it to be open', () => app.has('title Club'));
    ok('joined one by its link, which is open');
    await right('guild Club');
    await app.click('Invite People');
    await app.place('make-invite');
    await rest(500);
    await app.click('invite-uses');
    await app.click('5 uses');
    await app.click('make-invite');
    await rest(500);
    await app.click('copy-invite');
    const link = await until('an invite', () => { const it = clipboard(app.display); return /\/invite\/[A-Za-z0-9]+$/.test(it) && it; });
    const invites = await asked(ben.page, 'GET', `guilds/${club.id}/invites`);
    if (!invites.some((it) => link.endsWith(it.code) && it.max_uses === 5)) throw new Error(`Not so: five uses ${JSON.stringify(invites)}`);
    await app.key('Escape');
    await app.gone('dialog');
    ok('invited somebody, five times');
    await asked(ben.page, 'PUT', `guilds/${club.id}/vanity-url`, { code: 'the-club' });
    await right('guild Club');
    await app.click('Invite People');
    await app.click('copy-vanity');
    await until('the vanity link', () => clipboard(app.display).endsWith('/invite/the-club'));
    await app.picture(join(out, 'vanity.png'));
    await app.key('Escape');
    await app.gone('dialog');
    ok("a guild's own link");
    await right('guild Club');
    await app.click('Leave Guild');
    await app.click('confirm');
    await app.gone('dialog');
    await app.gone('guild Club');
    await app.place('row Friends');
    if ((await rail()).includes('Club')) throw new Error('Not so: they left it');
    ok('left one, after asking');
  });
} finally {
  await today.close();
}
