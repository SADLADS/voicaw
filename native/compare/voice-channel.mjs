// Being in a guild's voice channel, with the real program and somebody in today's app in Chrome: how the bar and the channel list
// look beside today's, who's heard, and what happens when it's lost, moved or left.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive
//   node compare/voice-channel.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// --pictures: only those. --acting: only what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to
// be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { level, quietRoom } from './room.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-voice-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const SIDE = { x: 0, y: 0, width: 332, height: HEIGHT };
const LONG = { timeout: 20000 };
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs, makeFriends, openChat, signUp } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-voice-room-'));

/** The way to the call server, which can be cut. */
const line = { sockets: new Set(), isCut: false, to: 0 };
line.server = createServer((socket) => {
  if (line.isCut) { socket.destroy(); return; }
  const there = connect(line.to, '127.0.0.1');
  for (const [one, other] of [[socket, there], [there, socket]]) {
    line.sockets.add(one);
    one.pipe(other);
    one.on('error', () => other.destroy()).on('close', () => { line.sockets.delete(one); other.destroy(); });
  }
});
await new Promise((done) => { line.server.listen(0, '127.0.0.1', done); });
line.cut = () => { line.isCut = true; for (const socket of line.sockets) socket.destroy(); };
const change = (path, said) => {
  if (!/\/channels\/\d+\/voice$/.test(path) || !said?.url) return;
  const url = new URL(said.url);
  line.to = Number(url.port);
  said.url = `ws://127.0.0.1:${line.server.address().port}`;
};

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
  const { channels: [general], roles } = await bens('GET', `guilds/${guild}`);
  const everyone = (roles ?? await bens('GET', `guilds/${guild}/roles`)).find((role) => role.is_everyone).id;
  const makes = async (name, more = {}) => (await bens('POST', `guilds/${guild}/channels`, { name, type: 'voice', ...more })).id;
  const lounge = await makes('Lounge');
  const games = await makes('Games');
  const full = await makes('Full', { userLimit: 1 });
  const hall = await makes('Hall');
  const SPEAK = 1 << 13;
  await bens('PUT', `guilds/${guild}/channels/${hall}/overrides/role/${everyone}`, { allow: 0, deny: SPEAK });
  ok('a guild with voice channels');

  const goes = async (one, channel) => {
    await one.page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await one.page.click(`.guild-channel-link:has-text("${channel}")`, LONG);
    await one.page.waitForSelector('.voice-bar-status.connected', LONG);
  };
  /** Who's in a channel as the server has it. */
  const inside = async (channel) => (await bens('GET', `guilds/${guild}`)).channels.find((one) => one.id === channel).voice;
  const isIn = (channel, what) => until(what, async () => (await inside(channel)).some((one) => one.user_id === ann.id), 20000);
  const mutes = async (one) => {
    if (await one.page.isVisible('.user-panel button[aria-label="Mute"]')) await one.page.click('.user-panel button[aria-label="Mute"]');
  };

  const hasPictures = !process.argv.includes('--acting');
  await goes(ben, 'lounge');
  if (hasPictures) {
    const { page } = ann;
    await mutes(ben);
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
    await goes(ann, 'lounge');
    await mutes(ann);
    // What comes with later pieces.
    await page.addStyleTag({ content: '.guild-events-button, .guild-channel-chat-button, .voice-bar-chat, .voice-bar-action[aria-label*="oundboard"], .guild-menu-item:has(.fa-trophy) { display: none !important; }' });
    await page.mouse.move(900, 5);
    for (const theme of themes) {
      await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
      await rest(500);
      await page.screenshot({ path: join(out, `in-${theme}-today.png`), clip: SIDE });
    }
    await page.click('.voice-bar button[aria-label="Disconnect"]');
    ok("today's pictures");
  }
  await ann.page.context().close();

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':94', theme: themes[0], env: room.env, change }, async (first, { mine, start }) => {
    let app = first;
    const is = (stage) => until(`the bar to say ${stage}`, () => app.has(`voice ${stage}`), 40000);
    const joins = async (channel) => { await app.click(`channel ${channel}`); await is('Connected'); };
    const enters = async () => {
      await app.place('name');
      await app.click('name');
      await app.type(ann.name);
      await app.click('password');
      await app.type(ann.password);
      await app.key('Return');
      await app.click('guild Club');
    };
    await enters();
    if (hasPictures) {
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); await app.click('guild Club'); }
        await joins('lounge');
        await app.click('mute');
        await app.place(`in voice ${ben.name}`);
        await app.move([900, 40]);
        await rest(1200);
        const [native, theirs] = ['native', 'today'].map((whose) => join(out, `in-${theme}-${whose}.png`));
        await app.picture(native);
        execFileSync('mogrify', ['-crop', `${SIDE.width}x${SIDE.height}+${SIDE.x}+${SIDE.y + 32}`, '+repage', native]);
        console.log(`  in ${theme}: ${sideBySide(native, theirs, join(out, `in-${theme}.png`)).toFixed(2)} % differs`);
      }
      return;
    }

    const plays = async (what, isIt) => { await until(what, async () => isIt(await room.loudest(700)), 15000); ok(what); };
    const heard = async (what, isIt) => { await until(what, async () => isIt(await level(ben.page)), 15000); ok(what); };
    let speech = room.speaks(20);
    await joins('lounge');
    await isIn(lounge, 'the server to know');
    await ben.page.waitForSelector(`.voice-member[data-user-id="${ann.id}"]`, LONG);
    ok('pressing it is being in it: ben sees us there');
    await plays("they're heard here", (it) => it > 0.05);
    await heard("we're heard there", (it) => it > 0.02);
    await until('them to talk', () => app.has(`talking ${ben.name}`));
    await app.picture(join(out, 'talking.png'), { moves: true });
    ok('and seen to talk');
    await app.click('mute');
    await until('the server to know', async () => (await inside(lounge)).some((one) => one.user_id === ann.id && one.self_mute));
    await heard('muted: nobody hears us, and everybody sees it', (it) => it < 0.003);
    await app.click('mute');
    await until('the server to know', async () => (await inside(lounge)).some((one) => one.user_id === ann.id && !one.self_mute));

    const them = () => (app.has(`talking ${ben.name}`) ? `talking ${ben.name}` : `in voice ${ben.name}`);
    const right = async (what) => { const [x, y, width, height] = await app.place(what); return [Math.round(x + width - 60), Math.round(y + height / 2)]; };
    await app.click(await right(them()));
    await app.place('volume-menu');
    await app.key('Home');
    await plays('as quiet as they can be: not heard', (it) => it < 0.003);
    await app.picture(join(out, 'volume.png'), { moves: true });
    await app.click('reset-volume');
    await plays('and as loud as they come', (it) => it > 0.05);
    await app.key('Escape');
    await app.gone('volume-menu');
    await app.click(await right(them()), 3);
    await app.place('volume-menu');
    await app.key('Escape');
    await app.gone('volume-menu');
    await app.click(`picture in voice ${ben.name}`);
    await app.place('card');
    check(!app.has('volume-menu'), 'their picture opens their card');
    await rest(400);
    await app.picture(join(out, 'card.png'), { moves: true });
    await app.key('Escape');
    await app.gone('card');

    // Elsewhere, and back.
    await app.click('channel general');
    await app.place('message-box');
    await app.place('call-bar');
    await app.click('call-title');
    await app.gone('message-box');
    ok('the bar stays wherever one goes, and leads back');

    await bens('PATCH', `guilds/${guild}/channels/${lounge}`, { bitrate: 128000 });
    await rest(1500);
    await heard('another bitrate: still heard', (it) => it > 0.02);

    // The owner moves us.
    await bens('PUT', `guilds/${guild}/voice/members/${ann.id}`, { channelId: games });
    await isIn(games, 'us to be moved');
    await is('Connected');
    check(!app.has('call-notice') && !(await inside(lounge)).some((one) => one.user_id === ann.id), 'moved to another one');

    // The network goes, and comes back.
    line.cut();
    await is('Reconnecting');
    await app.picture(join(out, 'lost.png'));
    await rest(17000);
    check(app.has('voice Reconnecting'), "lost: it's tried again and again");
    line.isCut = false;
    await is('Connected');
    await isIn(games, 'us to be back');
    ok('and joined again by itself');
    await until('us to be heard as before', async () => (await inside(games)).some((one) => one.user_id === ann.id && !one.self_mute));
    check(!app.has('call-trouble'), 'and nobody is muted by that');
    line.cut();
    await is('Reconnecting');
    await app.click('hang-up');
    await app.gone('call-bar');
    line.isCut = false;
    await rest(3000);
    check(!app.has('call-bar'), 'left while it was lost: it stays left');

    // Where we may not.
    await goes(ben, 'full');
    await app.click('channel full');
    await app.place('call-notice');
    await app.picture(join(out, 'full.png'));
    ok("full: it's said");
    await app.click('dismiss-notice');
    await app.gone('call-notice');
    await joins('games');
    await rest(1500);
    check((await inside(games)).some((one) => one.user_id === ann.id && !one.self_mute), 'joined again: not muted');
    await joins('hall');
    await app.place('bar-no-speaking');
    await app.picture(join(out, 'hall.png'));
    ok('where we may not speak, the bar says so');
    // Once they may not be there at all.
    const CONNECT = 1 << 12;
    await bens('PUT', `guilds/${guild}/channels/${hall}/overrides/role/${everyone}`, { allow: 0, deny: CONNECT });
    await app.place('call-notice');
    ok("put out: it's said");
    await app.click('dismiss-notice');

    // A call takes its place.
    await joins('lounge');
    await openChat(ben.page, ann.id);
    await ben.page.click(`button[aria-label="Call ${ann.name}"]:not([disabled])`, LONG);
    await app.click('accept');
    await app.place('call-lasts');
    await until('us to be out of it', async () => !(await inside(lounge)).length);
    ok('a call takes its place');
    await app.click('call-hang-up');
    await app.gone('call-bar');
    speech.kill();

    // Logging out leaves it.
    await app.click('guild Club');
    await joins('lounge');
    await isIn(lounge, 'us to be in it');
    await app.click('me');
    await app.click('log-out');
    await app.place('log-in');
    await until('us to be out of it', async () => !(await inside(lounge)).length, 20000);
    ok('logging out leaves it');
    await until('the microphone to be off', () => !room.listens());
    ok('and the microphone is off');
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  await room?.close();
  await today.close();
  line.server.close();
  rmSync(folder, { recursive: true, force: true });
}
