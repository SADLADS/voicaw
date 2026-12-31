// A guild's list of channels: categories, threads, who's in voice, what's unread, its menus and notification settings, beside
// today's app. Needs cargo build -p voicaw-app --features drive
//   node compare/channels.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// --pictures: only those. --acting: only what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to
// be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, clipboard, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-channels-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const LIST = { x: 72, y: 0, width: 260, height: HEIGHT - 60 };
const MENU = { x: 72, y: 0, width: 600, height: HEIGHT - 60 };
const DIALOG = { x: 300, y: 120, width: 500, height: 480 };
/** Of the window under its title bar, what's compared. */
const PARTS = { list: LIST, voice: LIST, over: LIST, head: LIST, menu: MENU, category: MENU, notifications: DIALOG };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const { fakeMicArgs, signUp } = await import('../../e2e/helpers.mjs');
const today = await startToday(fakeMicArgs());

try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  const { id: guild } = await asked(ben.page, 'POST', 'guilds', { name: 'Club' });
  const { code } = await asked(ben.page, 'POST', `guilds/${guild}/invites`, {});
  await asked(page, 'POST', `invites/${code}`);
  const { channels: [general], categories: [texts] } = await asked(ben.page, 'GET', `guilds/${guild}`);
  const made = {};
  const makes = async (name, more = {}) => { made[name] = (await asked(ben.page, 'POST', `guilds/${guild}/channels`, { name, ...more })).id; };
  const section = async (name) => (await asked(ben.page, 'POST', `guilds/${guild}/categories`, { name })).id;
  const shut = await section('Shut away');
  const hush = await section('Hushed');
  const talk = await section('Talking');
  // One after another: they're listed as they were made.
  for (const [name, more] of [
    ['tasks', { type: 'list' }], ['papers', { type: 'doc' }],
    ['news', { categoryId: texts.id }], ['calls', { categoryId: texts.id }], ['quiet', { categoryId: texts.id }],
    ['a-channel-with-a-very-long-name-that-goes-on', { categoryId: texts.id }],
    ['Lounge', { type: 'voice', categoryId: talk, userLimit: 5 }], ['Full', { type: 'voice', categoryId: talk, userLimit: 1 }],
    ['hidden', { categoryId: shut }], ['seen', { categoryId: shut }], ['whisper', { categoryId: hush }],
  ]) await makes(name, more);
  // Hers to see, by a role of hers.
  const { id: role } = await asked(ben.page, 'POST', `guilds/${guild}/roles`, { name: 'Mods' });
  await asked(ben.page, 'PUT', `guilds/${guild}/members/${ann.id}/roles`, { roleIds: [role] });
  await makes('secret', { private: true, roleIds: [role], categoryId: texts.id });
  const says = (channel, content) => asked(ben.page, 'POST', `channels/${channel}/messages`, { content });
  const calls = (channel, times) => Promise.all(Array.from({ length: times }, () => says(channel, `<@${ann.id}> look`)));
  const thread = (await asked(ben.page, 'POST', `channels/${general.id}/threads`, { name: 'An aside' })).id;
  const other = (await asked(ben.page, 'POST', `channels/${general.id}/threads`, { name: 'Another' })).id;
  // Mentioned, she follows them.
  await calls(thread, 2);
  await calls(other, 1);
  await says(made.news, 'Something new');
  await calls(made.calls, 3);
  await asked(page, 'PUT', `channels/${made.quiet}/mute`, { duration: null });
  await calls(made.quiet, 1);
  await says(made.seen, 'Look here');
  await asked(page, 'PUT', `guilds/${guild}/categories/${hush}/mute`, { duration: null });
  await says(made.whisper, 'Nobody hears this');
  ok('a guild with everything in it');

  /** Who's in voice and what they watch, as if. */
  let isPretending = true;
  const change = (path, said) => {
    if (!isPretending || !said?.channels || !path.endsWith(`/guilds/${guild}`)) return;
    const quiet = { self_mute: false, self_deaf: false, self_stream: false, self_video: false, listening: true };
    for (const channel of said.channels) {
      if (channel.name === 'lounge') {
        channel.voice = [{ user_id: ben.id, ...quiet, self_mute: true, self_stream: true, self_video: true }, { user_id: ann.id, ...quiet, self_mute: true, self_deaf: true }];
        channel.watch_party = { source: 'youtube', video_id: 'abc', title: 'A film about birds and what they say', playing: true };
      }
      if (channel.name === 'full') { channel.voice = [{ user_id: ben.id, ...quiet }]; channel.watch_party = { source: 'youtube', video_id: 'abc', title: null, playing: false }; }
    }
  };

  const drawn = async (theme) => {
    const shot = async (what) => { await rest(500); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PARTS[what] }); };
    await page.evaluate(([name, closed]) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); localStorage.setItem('collapsedCategories', closed); }, [theme, JSON.stringify([shut])]);
    await page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await page.waitForSelector('.guild-thread');
    // What comes with later pieces.
    await page.addStyleTag({ content: '.guild-events-button, .guild-channel-chat-button, .guild-menu-item:has(.fa-trophy) { display: none !important; }' });
    await page.mouse.move(900, 5);
    await rest(500);
    await shot('list');
    await page.evaluate(() => { const list = document.querySelector('.guild-channel-list'); list.scrollTop = list.scrollHeight; });
    await shot('voice');
    await page.evaluate(() => { document.querySelector('.guild-channel-list').scrollTop = 0; });
    await page.hover('.guild-channel:has-text("quiet") .guild-channel-link');
    await shot('over');
    await page.click('.guild-header-button');
    await page.waitForSelector('.guild-menu');
    await page.mouse.move(900, 5);
    await shot('head');
    await page.click('.guild-menu-item:has-text("Notification Settings")');
    await page.waitForSelector('input[type="radio"]');
    await page.mouse.move(900, 5);
    await shot('notifications');
    await page.keyboard.press('Escape');
    await rest(300);
    const right = async (what) => { await page.click(what, { button: 'right', position: { x: 40, y: 12 } }); await page.waitForSelector('[role="menuitem"]'); };
    await right('.guild-channel:has-text("calls") .guild-channel-link');
    await page.mouse.move(900, 5);
    await shot('menu');
    await page.keyboard.press('Escape');
    await rest(300);
    await right('.guild-category-toggle:has-text("Hushed")');
    await page.mouse.move(900, 5);
    await shot('category');
    await page.keyboard.press('Escape');
  };

  const others = { closed_categories: [shut] };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':94', theme: themes[0], change }, async (app, { mine, start }) => {
    mine.wear(themes[0], others);
    app = await start();
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.click('guild Club');
    await app.click('channel general');
    const right = async (what) => {
      await app.place(what);
      await rest(300);
      const [x, y] = await app.place(what);
      await app.click([Math.round(x + 40), Math.round(y + 12)], 3);
    };
    const seen = async (theme) => {
      const shot = async (what) => { await rest(500); await app.picture(join(out, `${what}-${theme}-native.png`)); };
      const closes = async () => { await app.key('Escape'); await rest(300); };
      await app.place('thread An aside');
      await app.click('channel general');
      await app.move([900, 40]);
      await rest(500);
      await shot('list');
      await app.wheel('channel quiet', 20);
      await app.move([900, 40]);
      await shot('voice');
      await app.wheel('channel lounge', -20);
      await rest(300);
      await app.move('channel quiet');
      await shot('over');
      await app.click('guild-head');
      await app.place('Notification Settings');
      await app.move([900, 40]);
      await shot('head');
      await app.click('Notification Settings');
      await app.place('level Only @mentions');
      await app.move([900, 40]);
      await shot('notifications');
      await closes();
      await right('channel calls');
      await app.place('Mark As Read');
      await app.move([900, 40]);
      await shot('menu');
      await closes();
      await right('category Hushed');
      await app.place('Collapse Category');
      await app.move([900, 40]);
      await shot('category');
      await closes();
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      await page.route(`**/api/guilds/${guild}`, async (route) => {
        const response = await route.fetch();
        const said = await response.json();
        change(new URL(route.request().url()).pathname, said);
        await route.fulfill({ response, json: said });
      });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme, others); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const [what, part] of Object.entries(PARTS)) {
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${part.width}x${part.height}+${part.x}+${part.y + 32}`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    isPretending = false;
    app = await start();
    await app.place('thread An aside');
    const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
    const pick = async (what, ...items) => {
      await right(what);
      for (const item of items) { await app.place(item); await rest(200); await app.click(item); }
      await app.gone(items.at(-1));
    };
    const copied = (what) => until(`${what} to be copied`, () => { try { return clipboard(app.display).endsWith(what); } catch { return false; } });
    const unread = async () => (await asked(page, 'GET', 'guild-unread')).map((it) => it.channel_id);

    // A closed category lists what's new in it, and is still closed the next time.
    await app.place('channel seen');
    check(!app.has('channel hidden'), 'closed, it lists only what is new');
    await app.click('category Shut away');
    await app.place('channel hidden');
    await app.click('category Shut away');
    await app.gone('channel hidden');
    await pick('category Shut away', 'Expand Category');
    await app.place('channel hidden');
    app = await start();
    await app.place('channel hidden');
    await pick('category Shut away', 'Collapse Category');
    await app.gone('channel hidden');
    ok('categories open and close, also for the next time');

    // Where they lead.
    await app.click('channel news');
    // Left before it's there, it isn't read: as in today's app.
    await until('it to be read', async () => !(await unread()).includes(made.news));
    await app.click('thread An aside');
    await until('the thread to be open', () => app.has('thread An aside'));
    await pick('channel calls', 'Copy Link');
    await copied(`/guild/${guild}/${made.calls}`);
    await pick('channel calls', 'Copy Channel ID');
    await copied(String(made.calls));
    await app.wheel('channel quiet', 20);
    await pick('category Talking', 'Copy Category ID');
    await copied(String(talk));
    ok('links and ids are copied');

    await app.wheel('channel lounge', -20);
    await rest(300);
    await pick('channel calls', 'Mark As Read');
    await app.gone('mentions in calls');
    await until('the server to know', async () => !(await unread()).includes(made.calls));
    await pick('category Text Channels', 'Mark As Read');
    await until('the server to know', async () => { const all = await unread(); return ![made.news, made.quiet].some((it) => all.includes(it)); });
    check((await unread()).includes(made.seen), 'only what is in it was read');
    ok('a channel is read, and a category');

    const muted = async (what, id) => (await asked(page, 'GET', what)).some((it) => Object.values(it).includes(id));
    await pick('channel news', 'Mute Channel', 'For 3 hours');
    await until('it to be muted', () => muted('channel-mutes', made.news));
    await pick('channel news', 'Unmute Channel');
    await until('it not to be', async () => !(await muted('channel-mutes', made.news)));
    await app.wheel('channel quiet', 20);
    await rest(300);
    await pick('category Talking', 'Mute Category', 'For 3 hours');
    await until('it to be muted', () => muted('category-mutes', talk));
    await pick('category Talking', 'Unmute Category');
    await until('it not to be', async () => !(await muted('category-mutes', talk)));
    await app.wheel('channel lounge', -20);
    await rest(300);
    await pick('channel news', 'Notification Settings', 'All messages');
    const level = async () => (await asked(page, 'GET', 'channel-notifications')).find((it) => it.channel_id === made.news)?.level;
    await until('its own level', async () => await level() === 'all');
    await pick('channel news', 'Notification Settings', 'Use Guild Default');
    await until('none of its own', async () => !(await level()));
    ok('muted and not any more, told of everything and as the guild says');

    // Under its name: a second click only closes it.
    await app.click('guild-head');
    await app.place('Leave Guild');
    await rest(300);
    await app.click('guild-head');
    await app.gone('Leave Guild');
    await rest(400);
    check(!app.has('Leave Guild'), 'it stays closed');
    await app.click('guild-head');
    await app.click('Notification Settings');
    await app.click('level Nothing');
    const guildLevel = async () => (await asked(page, 'GET', `guilds/${guild}`)).my_notify_level;
    await until('nothing to be told', async () => await guildLevel() === 'none');
    await app.key('Up');
    await until('only mentions', async () => await guildLevel() === 'mentions');
    await app.click('done');
    await app.gone('dialog');
    ok("its name's menu opens and closes, and what to be told of is kept at once");

    // What others do is seen at once.
    await says(made.hidden, 'Now this one');
    await app.place('channel hidden');
    await calls(made.news, 2);
    await app.place('mentions in news');
    await asked(ben.page, 'PATCH', `guilds/${guild}/channels/${made.papers}`, { name: 'documents' });
    await app.place('channel documents');
    await ben.page.goto(`${WEB}/guild/${guild}/${made.Lounge}`);
    await ben.page.click('.voice-view-join', { timeout: 20000 });
    await app.place(`in voice ${ben.name}`);
    await ben.page.click('.voice-view-controls button[aria-label="Disconnect"]');
    await app.gone(`in voice ${ben.name}`);
    ok('said, renamed, and somebody comes to talk and goes');

    // Only who may delete is offered it.
    await right('channel tasks');
    await app.place('Copy Link');
    check(!app.has('Delete Channel'), 'she may not delete it');
    await app.key('Escape');
    const MANAGE = 16;
    const { roles } = await asked(ben.page, 'GET', `guilds/${guild}`);
    const mods = roles.find((it) => it.id === role);
    await asked(ben.page, 'PATCH', `guilds/${guild}/roles/${role}`, { permissions: mods.permissions | MANAGE });
    await rest(700);
    await app.click('channel tasks');
    await right('channel tasks');
    await app.click('Delete Channel');
    await app.click('confirm');
    await app.gone('dialog');
    await app.gone('channel tasks');
    await until('the first to be open', () => app.has('title Club') || app.has('channel papers'));
    await pick('category Hushed', 'Delete Category');
    await app.click('confirm');
    await app.gone('category Hushed');
    await app.place('channel whisper');
    ok('a channel is deleted, and a category, whose channel stays');

    // Gone on another device: so is what's about it.
    await right('channel whisper');
    await app.place('Copy Link');
    await asked(ben.page, 'DELETE', `guilds/${guild}/channels/${made.whisper}`);
    await app.gone('Copy Link');
    ok("a channel that's gone closes its menu");
  });
} finally {
  await today.close();
}
