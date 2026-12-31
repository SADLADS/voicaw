// Who and what is mentioned in a guild's channel, drawn and suggested, and guilds' own emoji: in messages, in the box, by their
// names and in the picker, beside today's app. Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/mentions.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-mentions-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar, what's compared. */
const PAGE = { x: 332, y: 0, width: SIZE.width - 332, height: HEIGHT };
const PARTS = ['said', 'people', 'roles', 'channels', 'emoji', 'boxed', 'picker', 'found'];
const AWAY = [200, 700];
const [VIEW, MENTION_EVERYONE] = [1 << 0, 1 << 14];
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const folder = mkdtempSync(join(tmpdir(), 'voicaw-emoji-'));
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const [ann, ben, cid] = await Promise.all(['ann', 'ben', 'cid'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const makes = async (name) => {
    const { id } = await bens('POST', 'guilds', { name });
    const { code } = await bens('POST', `guilds/${id}/invites`, {});
    for (const who of [ann, cid]) await asked(who.page, 'POST', `invites/${code}`);
    return { id, ...await bens('GET', `guilds/${id}`) };
  };
  const [club, attic] = [await makes('Club'), await makes('Attic Rooms')];
  const channel = async (guild, name, more = {}) => (await bens('POST', `guilds/${guild.id}/channels`, { name, categoryId: guild.categories[0].id, ...more })).id;
  const role = async (name, color, who, more = {}) => {
    const { id } = await bens('POST', `guilds/${club.id}/roles`, { name, color });
    await bens('PATCH', `guilds/${club.id}/roles/${id}`, more);
    if (who) await bens('PUT', `guilds/${club.id}/members/${who.id}/roles`, { roleIds: [id] });
    return id;
  };
  const [mods, cooks, plain] = [await role('Mods', 0x2ecc71, ann, { mentionable: true }), await role('Cooks', 0xe67e22, null, { mentionable: true }), await role('Plain', null, null)];
  const [general] = club.channels;
  const [long, secret, loft] = [await channel(club, 'long-walks'), await channel(club, 'mods-only', { private: true, roleIds: [mods] }), await channel(attic, 'loft')];
  await channel(club, 'lounge', { type: 'voice' });
  const emoji = async (guild, name, shades) => {
    const file = join(folder, `${name}.png`);
    execFileSync('convert', ['-size', '96x96', 'xc:none', '-fill', shades, '-draw', 'circle 48,48 48,6', '-fill', 'white', '-draw', 'circle 34,38 34,30', '-draw', 'circle 62,38 62,30', file]);
    const { emoji: made, uploadUrl } = await bens('POST', `guilds/${guild.id}/emojis`, { name, type: 'image/png', size: readFileSync(file).length });
    const put = await fetch(uploadUrl, { method: 'PUT', headers: { 'Content-Type': 'image/png' }, body: readFileSync(file) });
    check(put.ok, `an emoji is stored: ${put.status}`);
    await bens('POST', `guilds/${guild.id}/emojis/${made.id}/ready`, {});
    return made.id;
  };
  const [blob, blobby, party] = [await emoji(club, 'blob', '#e67e22'), await emoji(club, 'blobby', '#9b59b6'), await emoji(attic, 'party_blob', '#2ecc71')];
  const says = async (to, content) => (await bens('POST', `channels/${to}/messages`, { content })).id;
  await says(general.id, `<@${ann.id}> and <@${cid.id}>, and <@99999> who left`);
  await says(general.id, `<@&${mods}> and <@&${cooks}> and <@&${plain}> and <@&99999>`);
  await says(general.id, '@everyone is told, and @here too, but not me@here.test or `@everyone`');
  await says(general.id, `See <#${long}> and <#${loft}> and <#99999>`);
  await says(general.id, `${WEB}/guild/${club.id}/${long} and a link to it: https://app.voicaw.com/guild/${attic.id}/${loft}`);
  await says(general.id, `A <:blob:${blob}> in a line, <:party_blob:${party}>, and one that is gone: <:gone:99999>`);
  await says(general.id, `<:blob:${blob}><:blobby:${blobby}>`);
  ok('guilds with roles, channels and emoji of their own');

  const opened = async (to) => {
    await page.goto(`${WEB}/guild/${club.id}/${to}`);
    await page.waitForSelector('.ProseMirror');
    await page.addStyleTag({ content: '.threads-button, .channel-header .guild-search, .channel-header [class*="search"] { display: none !important; }' });
    await page.mouse.move(...AWAY);
  };
  const BOXED = [['@ann', `@ann`], ['#long', '#long'], [':blobb', ':blobb'], ['@mod', '@mod']];
  const drawn = async (theme) => {
    const shot = async (what) => { await rest(500); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PAGE }); };
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); }, theme);
    await opened(general.id);
    await page.waitForSelector('.custom-emoji-missing');
    await page.waitForSelector('.channel-mention:has-text("loft")');
    await shot('said');
    await page.click('.ProseMirror');
    await page.mouse.move(...AWAY);
    for (const [what, typed] of [['people', '@'], ['roles', '@o'], ['channels', '#'], ['emoji', ':blob']]) {
      await page.keyboard.type(typed);
      await page.waitForSelector('.emoji-suggestions');
      await shot(what);
      await page.keyboard.press('Control+a');
      await page.keyboard.press('Backspace');
    }
    for (const [typed] of BOXED) { await page.keyboard.type(typed); await page.waitForSelector('.emoji-suggestions'); await page.keyboard.press('Enter'); }
    await shot('boxed');
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Backspace');
    await page.click('.emoji-button, [aria-label="Add emoji"], [aria-label="Emoji"]');
    await page.waitForSelector('.emoji-picker-item');
    await page.mouse.move(...AWAY);
    await shot('picker');
    await page.keyboard.type('blob');
    await shot('found');
    await page.keyboard.press('Escape');
  };

  // Links to the app are to where it finds its server.
  let own = WEB;
  const change = (path, said) => {
    if (!/\/channels\/\d+\/messages/.test(path) || !Array.isArray(said)) return;
    for (const one of said) one.content = one.content.replaceAll(/https?:\/\/[^/ ]+(?=\/guild\/)/g, own);
  };
  await page.evaluate(() => localStorage.setItem('showMemberList', 'false'));
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':93', theme: themes[0], always: { hides_guild_members: true }, change }, async (first, { between, mine, start }) => {
    own = `http://127.0.0.1:${between.port}`;
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const away = () => app.move([AWAY[0], AWAY[1] + 32]);
    const goes = async (name) => { await app.place(`channel ${name}`); await rest(300); await app.click(`channel ${name}`); await rest(900); await away(); };
    const empties = async () => { await app.key('ctrl+a'); await app.key('BackSpace'); };
    const boxes = async () => {
      for (const [typed] of BOXED) { await app.type(typed); await app.place('suggestions'); await rest(200); await app.key('Return'); }
    };
    const seen = async (theme) => {
      const shot = async (what) => { await rest(500); await app.picture(join(out, `${what}-${theme}-native.png`)); };
      if (!app.has('channel general')) await app.click('guild Club');
      await goes('general');
      await rest(900);
      await shot('said');
      await app.click('message-box');
      await away();
      for (const [what, typed] of [['people', '@'], ['roles', '@o'], ['channels', '#'], ['emoji', ':blob']]) {
        await app.type(typed);
        await app.place('suggestions');
        await shot(what);
        await empties();
      }
      await boxes();
      await shot('boxed');
      await empties();
      await app.click('emoji');
      await app.place('emoji-picker');
      await away();
      await shot('picker');
      await app.type('blob');
      await shot('found');
      await app.key('Escape');
      await app.gone('emoji-picker');
    };
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    if (!process.argv.includes('--acting')) {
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

    const last = async (to) => (await asked(page, 'GET', `channels/${to}/messages?limit=5`)).at(-1);
    if (!app.has('channel general')) await app.click('guild Club');
    await goes('general');
    await app.click('message-box');
    await boxes();
    await app.type('and :blob: ');
    await app.key('Return');
    const written = `<@${ann.id}> <#${long}> <:blobby:${blobby}> <@&${mods}> and <:blob:${blob}>`;
    await until('what was picked to be sent', async () => (await last(general.id)).content.trim().replace(/ +/g, ' ') === written)
      .catch(async () => { throw new Error(`Sent: ${(await last(general.id)).content}`); });
    ok('people, roles, channels and emoji go in as they are picked, and an emoji by its whole name');

    await app.click('emoji');
    await app.place('emoji-picker');
    await app.type('party blob');
    await rest(300);
    await app.move('first-emoji');
    await rest(900);
    await app.picture(join(out, 'from.png'));
    await app.key('Return');
    await app.gone('emoji-picker');
    await app.key('Return');
    await until('the emoji to be sent', async () => (await last(general.id)).content.trim() === `<:party_blob:${party}>`);
    ok('another guild\'s emoji, from the picker');

    // Only those who see a channel are offered there.
    await goes('mods-only');
    await app.click('message-box');
    await app.type('@');
    await app.place('suggestions');
    await rest(400);
    await app.picture(join(out, 'offered.png'));
    await empties();
    await app.type('@cid');
    await rest(500);
    check(!app.has('suggestions'), 'who does not see the channel is not offered');
    await empties();
    // With another role, cid sees it.
    await bens('PUT', `guilds/${club.id}/members/${cid.id}/roles`, { roleIds: [mods] });
    await rest(900);
    await app.type('@cid');
    await app.place('suggestions');
    await empties();
    ok('those who see the channel are offered, as that changes');

    const everyone = club.roles.find((one) => one.is_everyone).id;
    await app.type('@every');
    await rest(400);
    check(!app.has('suggestions'), 'nobody is offered everybody who may not tell them');
    await empties();
    const { my_permissions: may } = await asked(cid.page, 'GET', `guilds/${club.id}`);
    await bens('PATCH', `guilds/${club.id}/roles/${everyone}`, { permissions: may | VIEW | MENTION_EVERYONE });
    await rest(900);
    await app.type('@every');
    await app.place('suggestions');
    await empties();
    ok('everybody is offered to those who may');

    // An emoji that is new, and one that is gone.
    await bens('DELETE', `guilds/${club.id}/emojis/${blobby}`);
    await rest(600);
    await app.type(':blobby');
    await rest(400);
    check(!app.has('suggestions'), 'an emoji that is gone is not offered');
    await empties();
    ok('an emoji is offered as long as it is there');

    // To where a mention leads, in a guild that was not opened.
    await goes('general');
    await opened(general.id);
    await page.waitForSelector('.channel-mention:has-text("loft")');
    await rest(900);
    const { x, y, width, height } = await page.locator('.channel-mention:has-text("loft")').first().boundingBox();
    await app.move([Math.round(x + width / 2), Math.round(y + height / 2 + 32)]);
    await rest(300);
    await app.picture(join(out, 'over.png'));
    await app.click([Math.round(x + width / 2), Math.round(y + height / 2 + 32)]);
    await app.place('channel loft');
    await rest(600);
    await app.picture(join(out, 'there.png'));
    ok('a mention of a channel leads there');

    // In an encrypted chat too, where the server cannot know them.
    await app.click('bird');
    await app.place('row Notes');
    await rest(300);
    await app.click('row Notes');
    await rest(900);
    await app.click('message-box');
    await app.type(`See <#${long}> :party_blob: and #long`);
    await rest(500);
    check(!app.has('suggestions'), 'channels are only offered in guilds');
    await app.key('Return');
    await rest(900);
    await away();
    await app.picture(join(out, 'notes.png'));
  });
} finally {
  rmSync(folder, { recursive: true });
  await today.close();
}
