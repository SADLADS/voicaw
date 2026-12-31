// Threads of a guild's channel, beside today's app. Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/threads.mjs <folder for pictures> [themes, or all; compact: dark, but on one line] [--pictures | --acting]
import { mkdirSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, clipboard, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-threads-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack', 'compact'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
/** Of the window under its title bar, what's compared: all but the rail. */
const PAGE = { x: 72, y: 0, width: SIZE.width - 72, height: HEIGHT };
const PARTS = ['channel', 'beside', 'menu', 'full', 'empty', 'archived', 'list', 'create', 'none'];
const AWAY = [500, 300];
const display = process.env.DRIVE_DISPLAY ?? ':87';
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const today = await startToday();
const { signUp } = await import('../../e2e/helpers.mjs');

try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  const { page } = ann;
  const anns = (method, path, body) => asked(page, method, path, body);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild, channels: [general] } = await anns('POST', 'guilds', { name: 'Club' }).then(({ id }) => anns('GET', `guilds/${id}`));
  const { code } = await anns('POST', `guilds/${guild}/invites`, {});
  await bens('POST', `invites/${code}`);
  const { id: quiet } = await anns('POST', `guilds/${guild}/channels`, { name: 'quiet', categoryId: general.category_id });
  const { id: cooks } = await anns('POST', `guilds/${guild}/roles`, { name: 'Cooks' });
  await anns('PATCH', `guilds/${guild}/roles/${cooks}`, { color: 0xe67e22 });
  await anns('PUT', `guilds/${guild}/members/${ben.id}/roles`, { roleIds: [cooks] });
  const says = async (who, channel, content) => (await who('POST', `channels/${channel}/messages`, { content })).id;
  const starts = async (who, name, messageId) => (await who('POST', `channels/${general.id}/threads`, { name, messageId })).id;
  const all = async () => anns('GET', `channels/${general.id}/threads`);
  const trip = await starts(anns, 'Summer trip', await says(bens, general.id, 'Shall we plan the summer trip?'));
  await says(anns, trip, 'July works for me');
  await says(bens, trip, 'August is better, as **everybody** is back by then and it may even be warm by the sea');
  const plain = await says(anns, general.id, 'What about lunch,\n  <@5> or whoever is hungry today or tomorrow?');
  const old = await starts(bens, 'Last year', await says(anns, general.id, 'Remember last year'));
  await says(bens, old, 'I do');
  await anns('PATCH', `threads/${old}`, { archived: true });
  const ideas = await starts(bens, 'Random ideas with a name that is so long that there is hardly any room for it');
  for (const read of [general.id, trip, old, ideas]) {
    const last = (await anns('GET', `channels/${read}/messages`)).at(-1);
    if (last) await anns('POST', `channels/${read}/read`, { messageId: last.id });
  }
  ok('a guild with threads');

  const goesToday = async (path, sees) => {
    await page.goto(`${WEB}/guild/${guild}/${path}`);
    await page.waitForSelector(sees);
    // What comes with later pieces.
    await page.addStyleTag({ content: '.channel-header .guild-search, .channel-header [class*="search"] { display: none !important; }' });
    await page.mouse.move(...AWAY);
  };
  const drawn = async (theme) => {
    const shot = async (what) => { await page.mouse.move(...AWAY); await rest(600); await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PAGE }); };
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name === 'compact' ? 'dark' : name); localStorage.setItem('messageDisplay', name === 'compact' ? name : 'cozy'); }, theme);
    await goesToday(general.id, '.thread-start-notice');
    await shot('channel');
    await goesToday(`${general.id}?thread=${trip}`, '.thread-pane >> text=August is better');
    await shot('beside');
    await page.click('.thread-pane-menu-button');
    await page.waitForSelector('[role="menuitem"]');
    await shot('menu');
    await page.keyboard.press('Escape');
    await goesToday(`${general.id}?thread=${trip}&full=1`, '.thread-pane >> text=August is better');
    await shot('full');
    await goesToday(`${general.id}?thread=${ideas}`, '.thread-start-empty');
    await shot('empty');
    await goesToday(`${general.id}?thread=${old}`, '.thread-pane-archived');
    await shot('archived');
    await goesToday(general.id, '.thread-start-notice');
    await page.click('.threads-button');
    await page.waitForSelector('.thread-list-item');
    await shot('list');
    await page.keyboard.press('Escape');
    await page.click(`[data-msg-id="${plain}"] .dm-message-content`, { button: 'right' });
    await page.click('.context-menu >> text=Create Thread');
    await page.waitForSelector('#thread-name');
    await shot('create');
    await goesToday(quiet, '.chat-empty');
    await page.click('.threads-button');
    await page.waitForSelector('.pins-panel-empty');
    await shot('none');
  };

  // As if they weren't allowed to there, in the end.
  let isLimited = false;
  const { PERMISSIONS } = await import('../../client/src/utils/permissions.js');
  const change = (path, said) => {
    if (!isLimited || !path.endsWith(`/guilds/${guild}`)) return;
    for (const one of said?.channels ?? []) {
      if (one.id === quiet) one.my_permissions = Number(BigInt(one.my_permissions) & ~BigInt(PERMISSIONS.CREATE_THREADS) & ~BigInt(PERMISSIONS.SEND_MESSAGES_IN_THREADS));
    }
  };
  await used(out, { display, theme: themes[0], change }, async (first, { mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    const away = () => app.move([AWAY[0], AWAY[1] + 32]);
    const goes = async (channel = 'general') => {
      if (!app.has(`channel ${channel}`)) await app.click('guild Club');
      await app.place(`channel ${channel}`);
      await rest(300);
      await app.click(`channel ${channel}`);
      await until('the channel alone', () => !app.has('thread-pane'));
      await away();
      await rest(500);
    };
    /** A message's menu, pressed far from its picture and name. */
    const menuOf = async (message) => {
      const [x, y] = await app.place(`said ${message}`);
      await app.click([Math.round(x + 400), Math.round(y + 12)], 3);
      await app.place('Create Thread');
      await rest(300);
    };
    const seen = async (theme) => {
      const shot = async (what) => { await away(); await rest(500); await app.picture(join(out, `${what}-${theme}-native.png`)); };
      await goes();
      await app.place(`summary ${trip}`);
      await shot('channel');
      await app.click(`summary ${trip}`);
      await app.place('thread-start');
      await shot('beside');
      await app.click('thread-menu');
      await app.place('Copy Link');
      await shot('menu');
      await app.key('Escape');
      await app.click('thread-full');
      await app.gone('chat-header');
      await shot('full');
      await goes();
      await app.click(`summary ${ideas}`);
      await app.place('thread-start');
      await shot('empty');
      await app.click(`summary ${old}`);
      await app.place('thread-archived');
      await app.place('thread-start');
      await shot('archived');
      await goes();
      await app.click('threads');
      await app.place(`listed ${trip}`);
      await shot('list');
      await app.key('Escape');
      await menuOf(plain);
      await app.click('Create Thread');
      await app.place('thread-name');
      await shot('create');
      await app.key('Escape');
      await app.gone('dialog');
      await goes('quiet');
      await app.click('threads');
      await app.place('no-threads');
      await shot('none');
      await app.key('Escape');
    };
    if (!process.argv.includes('--acting')) {
      await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(...(theme === 'compact' ? ['dark', { messages: theme }] : [theme])); app = await start(); }
        await Promise.all([drawn(theme), seen(theme)]);
        for (const what of PARTS) {
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          execFileSync('mogrify', ['-crop', `${PAGE.width}x${PAGE.height}+${PAGE.x}+${PAGE.y + 32}`, '+repage', native]);
          console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        }
      }
    }
    if (process.argv.includes('--pictures')) return;

    // Something for the last part.
    const kept = (await bens('POST', `channels/${quiet}/threads`, { name: 'Kept', messageId: await says(bens, quiet, 'Hello') })).id;

    // From a message, called what it starts with.
    await goes();
    await menuOf(plain);
    await app.click('Create Thread');
    await app.place('thread-name');
    await rest(500);
    await app.key('Return');
    await app.gone('dialog');
    await app.place('thread-start');
    const lunch = (await all()).find((it) => it.starter_message_id === plain);
    check(lunch?.name === 'What about lunch, <@5> or whoever is hu…', `it is called what the message starts with, not ${lunch?.name}`);
    await app.place(`summary ${lunch.id}`);
    check(app.has('chat-header') && !app.has('guild-members') && !app.has('join-thread'), 'it is beside the channel, where the members were');
    await rest(700);
    await app.type('At noon');
    await app.key('Return');
    const inside = async (thread) => (await anns('GET', `channels/${thread}/messages`)).map((it) => it.content);
    await until('it to be in the thread', async () => (await inside(lunch.id)).includes('At noon'));
    check(!(await inside(general.id)).includes('At noon'), 'and only there');
    ok('started from a message, and written in');

    // One in the place of another; back is to before them.
    await app.click(`summary ${old}`);
    await app.place('thread-archived');
    await app.click('back');
    await app.gone('thread-pane');
    await app.place('guild-members');
    ok('one takes the place of another, and going back closes it');

    // In full, by the list and by its button, and back to the channel.
    await app.click('thread Summer trip');
    await app.place('thread-pane');
    await app.gone('chat-header');
    await app.click('thread-full');
    await app.place('chat-header');
    check(app.has('thread-pane'), 'it is beside its channel');
    await app.click('thread-full');
    await app.gone('chat-header');
    await app.click('thread-parent');
    await app.gone('thread-pane');
    await app.place('chat-header');
    ok('in full view and back');

    // What's new there is unread, unless it's open.
    await says(bens, trip, 'Or September?');
    await rest(1000);
    await away();
    await app.picture(join(out, 'unread.png'));
    await app.click('thread Summer trip');
    await app.place('thread-start');
    await says(bens, trip, 'Or October?');
    await rest(1500);
    await app.click('thread-parent');
    await app.gone('thread-pane');
    const left = JSON.stringify(await anns('GET', 'guild-unread'));
    check(!left.includes(String(trip)), `it is read: ${left}`);
    ok('what is new there is told of, and read');

    // Followed or not, and by writing there.
    await app.click(`summary ${trip}`);
    await app.place('thread-start');
    await app.click('thread-menu');
    await app.click('Leave Thread');
    await app.place('join-thread');
    await app.gone('thread Summer trip');
    await app.click('join-thread');
    await app.gone('join-thread');
    await app.place('thread Summer trip');
    ok('left and joined');

    // Renamed, archived and back.
    await app.click('thread-menu');
    await app.click('Rename Thread');
    await app.place('thread-name');
    await rest(400);
    await app.key('ctrl+a');
    await app.type('Winter trip');
    await app.key('Return');
    await app.gone('dialog');
    await app.place('thread Winter trip');
    await app.click('thread-menu');
    await app.click('Archive Thread');
    await app.place('thread-archived');
    await app.gone('thread Winter trip');
    await app.click('thread-menu');
    await app.click('Unarchive Thread');
    await app.gone('thread-archived');
    await app.click('thread-menu');
    await app.click('Copy Link');
    await until('the link', () => clipboard(display).endsWith(`/guild/${guild}/${general.id}?thread=${trip}`));
    await app.click('thread-menu');
    await app.click('Copy Thread ID');
    await until('the number', () => clipboard(display) === String(trip));
    ok('renamed, archived and back, and copied');

    // By itself, from the list and from the +.
    await app.click('threads');
    await app.place(`listed ${old}`);
    await app.click('create-thread');
    await app.place('thread-name');
    check(!app.has('threads-panel'), 'the list closes');
    await rest(400);
    await app.type('Songs');
    await app.key('Return');
    await app.gone('dialog');
    const songs = (await all()).find((it) => it.name === 'Songs');
    await app.place(`summary ${songs.id}`);
    await app.click('close-thread');
    await app.gone('thread-pane');
    await app.click('add');
    await app.click('Create thread');
    await app.place('thread-name');
    await app.key('Escape');
    await app.gone('dialog');
    ok('started by itself');

    // The list says what happens, and opens them.
    await app.click('threads');
    await app.place(`listed ${songs.id}`);
    await anns('DELETE', `threads/${songs.id}`);
    await app.gone(`listed ${songs.id}`);
    await app.gone(`summary ${songs.id}`);
    await app.click(`listed ${lunch.id}`);
    await app.place('thread-pane');
    check(!app.has('threads-panel'), 'it closes when one is opened');
    ok('the list is kept, and opens them');

    // Deleted here, and by others.
    await app.click('thread-menu');
    await app.click('Delete Thread');
    await app.place('confirm');
    await rest(400);
    await app.picture(join(out, 'deleting.png'));
    await app.click('confirm');
    await app.gone('thread-pane');
    check(!(await all()).some((it) => it.id === lunch.id), 'it is gone');
    // The line under its message goes too, and what's above comes down.
    await app.gone(`summary ${lunch.id}`);
    await rest(400);
    await app.click(`summary ${trip}`);
    await app.place('thread-start');
    await anns('DELETE', `threads/${trip}`);
    await app.gone('thread-pane');
    ok('deleted');

    // Where none may be started or written in.
    isLimited = true;
    app = await start();
    await goes('quiet');
    await app.click(`summary ${kept}`);
    await app.place('thread-start');
    await app.click('thread-full');
    await app.gone('chat-header');
    await app.gone('message-box');
    await app.click('thread-parent');
    await app.place('message-box');
    await app.click('threads');
    await app.place(`listed ${kept}`);
    check(!app.has('create-thread'), 'none can be started from the list');
    await app.click('close-threads');
    await app.gone('threads-panel');
    await app.click('add');
    await app.place('Create poll');
    check(!app.has('Create thread'), 'nor from the +');
    await app.key('Escape');
    ok('only what is allowed');
  });
} finally {
  await today.close();
}
