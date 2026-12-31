// What's written in a voice channel, with the real program and somebody in today's app in Chrome: beside the channel and by itself,
// the ways to it from the list, the header and the bar, and what's new there, beside today's.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins
//   node compare/voice-chat.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// --pictures: only those. --acting: only what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to
// be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { LONG } from './sharing.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-voice-chat-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs, makeFriends, signUp } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-voice-chat-room-'));

const today = await startToday(fakeMicArgs());
let room;
try {
  room = await quietRoom(folder);
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild } = await bens('POST', 'guilds', { name: 'Club' });
  const { code } = await bens('POST', `guilds/${guild}/invites`, {});
  await asked(ann.page, 'POST', `invites/${code}`);
  const { channels: [general] } = await bens('GET', `guilds/${guild}`);
  const makes = async (name) => (await bens('POST', `guilds/${guild}/channels`, { name, type: 'voice' })).id;
  const [lounge, still] = [await makes('lounge'), await makes('still')];
  const says = async (channel, content) => (await bens('POST', `channels/${channel}/messages`, { content })).id;
  const first = await says(lounge, 'Anyone up for a game tonight?');
  await says(lounge, 'The **usual** one, at nine.');
  ok('a guild with voice channels, and something written in one');
  await ben.page.goto(`${WEB}/guild/${guild}/${general.id}`);
  await ben.page.click('.guild-channel-link:has-text("lounge")', LONG);
  await ben.page.waitForSelector('.voice-view-controls', LONG);
  await ben.page.click('.voice-view-controls button[aria-label="Mute"]');

  const PARTS = { beside: 'beside the channel', outside: 'without being in it', empty: 'nothing written', news: 'something new there' };
  if (!process.argv.includes('--acting')) {
    const { page } = ann;
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
    const goes = async (channel, chat = '') => {
      await page.goto(`${WEB}/guild/${guild}/${channel}${chat}`);
      await page.waitForSelector('.guild-channel', LONG);
      await page.addStyleTag({ content: '.guild-events-button, .watch-party-toggle, .voice-view-button.soundboard-toggle, .voice-bar-action[aria-label*="oundboard"] { display: none !important; }' });
    };
    const drawn = async (what) => {
      await page.mouse.move(600, 5);
      await rest(600);
      for (const theme of themes) {
        await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
        await rest(300);
        await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      }
    };
    await goes(lounge, '?chat=1');
    await page.waitForSelector('.voice-chat-pane >> text=at nine', LONG);
    await page.waitForSelector('.voice-tile', LONG);
    await drawn('outside');
    await goes(still, '?chat=1');
    await page.waitForSelector('.voice-chat-pane .chat-empty', LONG);
    await drawn('empty');
    await goes(lounge, '?chat=1');
    await page.click('.voice-view-join', LONG);
    await page.waitForSelector('.voice-view-controls', LONG);
    await page.click('.voice-view-controls button[aria-label="Mute"]');
    await page.waitForSelector('.voice-chat-pane >> text=at nine', LONG);
    await drawn('beside');
    await page.click('.guild-channel-link:has-text("general")');
    await page.waitForSelector('.voice-chat-pane', { state: 'detached', ...LONG });
    const news = await says(lounge, 'Starting in five');
    await page.waitForSelector('.voice-bar-chat.unread', LONG);
    await drawn('news');
    await bens('DELETE', `guild-messages/${news}`);
    ok("today's pictures");
  }
  await ann.page.context().close();

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':94', theme: themes[0], env: room.env }, async (began, { mine, start }) => {
    let app = began;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.click('guild Club');

    if (!process.argv.includes('--acting')) {
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); await app.click('guild Club'); }
        const shot = async (what) => {
          await app.move([600, 40]);
          await rest(600);
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          await app.picture(native, { moves: true });
          execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+32`, '+repage', native]);
          console.log(`  ${PARTS[what]}, ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        };
        await app.place('channel lounge');
        await app.move('channel lounge');
        // Its button's only there once the pointer is on the line.
        await rest(300);
        await app.click('chat of lounge');
        await app.place(`said ${first}`);
        await app.place(`tile here ${ben.name}`);
        await shot('outside');
        await app.move('channel still');
        await rest(300);
        await app.click('chat of still');
        await app.gone(`said ${first}`);
        await rest(500);
        await shot('empty');
        await app.click('channel lounge');
        await app.place('voice-leave');
        await app.place(`tile here ${ann.name}`);
        await app.place(`said ${first}`);
        await app.click('mute');
        await shot('beside');
        await app.click('channel general');
        await app.gone('voice-chat-pane');
        const news = await says(lounge, 'Starting in five');
        await app.place('bar-chat-new');
        await shot('news');
        await bens('DELETE', `guild-messages/${news}`);
        await app.click('hang-up');
        await app.gone('call-bar');
      }
      return;
    }

    // ---- from the list, without being in it
    await app.click('channel general');
    await app.place('message-box');
    check(app.has('members') || app.has('show-members'), 'in a text channel');
    await app.place('chat of lounge');
    ok("what's new there: its button is seen without the pointer");
    check(!app.has('chat of still') || !(await bens('GET', `guilds/${guild}`)).channels.find((one) => one.id === still).voice.length, 'nobody in the other');
    await app.click('chat of lounge');
    await app.place('voice-chat-pane');
    await app.place(`said ${first}`);
    await app.place('join-voice');
    check(!app.has('voice-leave') && !app.has('call-bar'), "it's open beside the channel, and we aren't in that");
    await app.type("I'm in, give me ten minutes");
    await app.key('Return');
    const inLounge = async (words) => JSON.stringify(await bens('GET', `channels/${lounge}/messages`)).includes(words);
    await until('ben to have it', () => inLounge("I'm in, give me ten minutes"));
    ok('written in at once, as the box has the keyboard');
    const live = await says(lounge, 'Good');
    await app.place(`said ${live}`);
    ok('and what the others write comes');

    // ---- being in it
    await app.click('join-voice');
    await app.place('voice-leave');
    await app.place(`tile here ${ann.name}`);
    check(app.has('voice-chat-pane') && app.has('bar-chat'), 'in it, with its chat beside it');
    await app.click('mute');
    await app.click('bar-chat');
    await app.gone('voice-chat-pane');
    check(app.has('voice-leave'), "the bar's button closes it");
    await app.click('voice-chat');
    await app.place('voice-chat-pane');
    ok("the header's opens it");
    await app.click('close-voice-chat');
    await app.gone('voice-chat-pane');
    ok('its own closes it');

    // ---- something new
    await app.click('channel general');
    await app.place('message-box');
    await rest(500);
    check(!app.has('voice-chat-pane') && !app.has('bar-chat-new'), 'elsewhere, with nothing new');
    const news = await says(lounge, 'Starting in five');
    await app.place('bar-chat-new');
    await app.picture(join(out, 'news.png'), { moves: true });
    await app.click('bar-chat');
    await app.place(`said ${news}`);
    await app.gone('bar-chat-new');
    check(app.has('voice-leave'), 'something new: a dot, which goes once it was read, and we are still in it');
    await app.click('call-title');
    await app.gone('voice-chat-pane');
    const unseen = await says(lounge, 'Nobody reads this yet');
    await app.place('bar-chat-new');
    ok("being in the channel isn't reading what's written there");
    await app.click('mute-channel');
    await app.click('For 3 hours');
    await app.gone('bar-chat-new');
    await says(lounge, `<@${ann.id}> are you coming?`);
    await app.place('bar-chat-new');
    ok('muted, only a mention is new');
    await app.click('mute-channel');
    await app.click('Unmute Channel');
    await app.gone('Unmute Channel');

    // ---- found
    await app.click('search-box');
    await app.type('nobody reads');
    await app.key('Return');
    await app.click(`jump ${unseen}`);
    await app.place('voice-chat-pane');
    await app.place(`said ${unseen}`);
    ok('a message found there opens it');
    await app.click('close-results');
    await app.gone('results');

    // ---- its messages, and who else is there
    const [x, y] = await app.place(`said ${unseen}`);
    await app.click([Math.round(x + 200), Math.round(y + 12)], 3);
    await app.place('Reply');
    check(!app.has('Create Thread'), 'no threads there');
    await app.key('Escape');
    await app.picture(join(out, 'pane.png'), { moves: true });

    // ---- as it was left
    await app.click('channel general');
    await app.gone('voice-chat-pane');
    await app.click('channel still');
    await app.place('voice-chat-pane');
    ok('left open, the next one opens with it');
    app = await start();
    await app.click('guild Club');
    await app.click('channel lounge');
    await app.place('voice-chat-pane');
    // They're listed under it: what's below moves.
    await app.place(`tile here ${ann.name}`);
    ok('after a restart too');
    await app.click('close-voice-chat');
    await app.gone('voice-chat-pane');
    await app.click('channel general');
    await app.place('message-box');
    await app.click('channel still');
    await app.place('voice-page');
    await rest(500);
    check(!app.has('voice-chat-pane'), 'left closed, it stays closed');
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
