// A voice channel's page, with the real program and two people in today's app in Chrome: everybody as tiles, cameras, screens, what's
// pressed there and joining it, beside today's.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins
//   node compare/voice-page.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// --pictures: only those. --acting: only what everything does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to
// be others.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { LONG, films } from './sharing.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-voice-page-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const hasPictures = !process.argv.includes('--acting');
const HEIGHT = SIZE.height - 32;
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs, makeFriends, signUp } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-voice-page-room-'));
const drawing = ['-y', '-loglevel', 'error', '-f', 'lavfi', '-i', 'color=c=0xbb5522:s=640x720:r=10:d=1[l];color=c=0x008800:s=640x720:r=10:d=1[r];[l][r]hstack'];
const [film, kept, seen] = ['camera.y4m', 'kept.nv12', 'camera.nv12'].map((name) => join(folder, name));
execFileSync('ffmpeg', [...drawing, '-pix_fmt', 'yuv420p', film]);
execFileSync('ffmpeg', [...drawing, '-pix_fmt', 'nv12', '-frames:v', '1', '-f', 'rawvideo', kept]);
copyFileSync(kept, seen);

const today = await startToday([...fakeMicArgs(), `--use-file-for-fake-video-capture=${film}`]);
let room;
try {
  room = await quietRoom(folder);
  const [ann, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben, cat);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild } = await bens('POST', 'guilds', { name: 'Club' });
  const { code } = await bens('POST', `guilds/${guild}/invites`, {});
  for (const one of [ann, cat]) await asked(one.page, 'POST', `invites/${code}`);
  const { channels: [general], roles } = await bens('GET', `guilds/${guild}`);
  const everyone = (roles ?? await bens('GET', `guilds/${guild}/roles`)).find((role) => role.is_everyone).id;
  const makes = async (name, more = {}) => (await bens('POST', `guilds/${guild}/channels`, { name, type: 'voice', ...more })).id;
  const lounge = await makes('lounge');
  const empty = await makes('empty');
  const full = await makes('full', { userLimit: 1 });
  const quiet = await makes('quiet');
  const [CONNECT, LISTEN] = [1 << 12, 1 << 26];
  const denies = (channel, deny) => bens('PUT', `guilds/${guild}/channels/${channel}/overrides/role/${everyone}`, { allow: 0, deny });
  await denies(quiet, LISTEN);
  const closed = await makes('closed');
  await denies(closed, CONNECT);
  const crowd = await makes('crowd');
  await denies(crowd, CONNECT);
  /** More than there's room for: ben first and cat last, and nobody known between them. */
  let isCrowded = !hasPictures;
  const crowded = (said) => {
    const channel = isCrowded && said?.channels?.find?.((one) => one.id === crowd);
    if (channel) channel.voice = [ben.id, ...Array.from({ length: 38 }, (_, at) => 900000 + at), cat.id].map((user_id) => ({ user_id, username: `one${user_id}` }));
    return said;
  };
  ok('a guild with voice channels');

  await ben.page.addInitScript(films);
  const goes = async (one, channel) => {
    await one.page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await one.page.click(`.guild-channel-link:has-text("${channel}")`, LONG);
    await one.page.waitForSelector('.voice-view-controls', LONG);
    if (await one.page.isVisible('.voice-view-controls button[aria-label="Mute"]')) await one.page.click('.voice-view-controls button[aria-label="Mute"]');
  };
  const presses = (one, label) => one.page.click(`.voice-view-controls button[aria-label="${label}"]`, LONG);
  const shares = async (one) => { await presses(one, 'Share your screen'); await one.page.click('.go-live-dialog button:has-text("Go Live")'); await one.page.waitForSelector('.voice-view-controls button[aria-label="Stop sharing your screen"]', LONG); };
  const PARTS = { out: 'outside', in: 'everybody', cameras: 'with a camera', large: 'a camera large, a screen small', stage: 'a screen large', away: 'in its own window' };
  await goes(ben, 'lounge');
  await goes(cat, 'lounge');

  if (hasPictures) {
    const { page } = ann;
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
    // Seen from outside without having joined: a link doesn't.
    await page.goto(`${WEB}/guild/${guild}/${lounge}`);
    await page.waitForSelector('.voice-view-join', LONG);
    const hides = () => page.addStyleTag({ content: '.guild-events-button, .guild-channel-chat-button, .voice-bar-chat, .watch-party-toggle, .voice-view-button.soundboard-toggle, .voice-bar-action[aria-label*="oundboard"], .guild-menu-item:has(.fa-trophy) { display: none !important; } .voice-chat-button { width: 0 !important; padding: 0 !important; opacity: 0; margin-right: 0 !important; }' });
    await hides();
    const drawn = async (what) => {
      await page.mouse.move(600, 5);
      await rest(what === 'stage' || what === 'large' ? 3300 : 500);
      for (const theme of themes) {
        await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
        await rest(300);
        await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      }
    };
    await drawn('out');
    await page.click('.voice-view-join');
    await page.waitForSelector('.voice-view-controls', LONG);
    await presses(ann, 'Mute');
    await drawn('in');
    await presses(cat, 'Turn on camera');
    await page.waitForFunction(() => document.querySelector('.voice-view-cameras video')?.videoWidth > 0, null, LONG);
    await drawn('cameras');
    await shares(ben);
    await page.click('.voice-tile-watch', LONG);
    await page.waitForFunction(() => document.querySelector('.stream-view video')?.videoWidth > 0, null, LONG);
    await drawn('stage');
    await page.click('.voice-tile.video:not(.stream-tile)');
    await page.waitForSelector('.stream-tile', LONG);
    await drawn('large');
    await page.click('.stream-tile');
    await page.waitForSelector('.stream-view:not(.camera)', LONG);
    await page.mouse.move(700, 250);
    const [popup] = await Promise.all([page.waitForEvent('popup'), page.click('.stream-button[aria-label="Pop out"]')]);
    await popup.waitForFunction(() => document.querySelector('video')?.videoWidth > 0, null, LONG);
    await drawn('away');
    ok("today's pictures");
  }
  if (!hasPictures) {
    const { page } = ann;
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    await page.route(`**/api/guilds/${guild}`, async (route) => { const answer = await route.fetch(); await route.fulfill({ response: answer, json: crowded(await answer.json()) }); });
    await page.goto(`${WEB}/guild/${guild}/${crowd}`);
    await page.waitForFunction(() => document.querySelectorAll('.voice-tile').length === 40, null, LONG);
    const hidden = await page.evaluate(() => { const all = document.querySelector('.voice-view-tiles'); all.scrollTop = 0; return all.getBoundingClientRect().top - all.querySelector('.voice-tile').getBoundingClientRect().top; });
    console.log(`  today's first tile in a crowd is ${Math.round(hidden)} above where one can scroll to`);
    isCrowded = false;
  }
  await ann.page.context().close();
  const calm = async () => {
    if (await cat.page.isVisible('.voice-view-controls button[aria-label="Turn off camera"]')) await presses(cat, 'Turn off camera');
    if (await ben.page.isVisible('.voice-view-controls button[aria-label="Stop sharing your screen"]')) await presses(ben, 'Stop sharing your screen');
  };

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':94', theme: themes[0], env: { ...room.env, VOICAW_DRIVE_CAMERA: seen }, change: (_, said) => { crowded(said); } }, async (first, { mine, start }) => {
    let app = first;
    const [bens, cats, ours] = [ben, cat, ann].map((one) => (state) => `tile ${state} ${one.name}`);
    const inside = async (channel) => (await asked(ben.page, 'GET', `guilds/${guild}`)).channels.find((one) => one.id === channel).voice;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.click('guild Club');
    /** Without joining it: joined, then left. */
    const outside = async (channel) => { await app.click(`channel ${channel}`); await app.click('voice-leave'); await app.place('join-voice'); };

    if (hasPictures) {
      for (const theme of themes) {
        await calm();
        if (theme !== themes[0]) { mine.wear(theme); app = await start(); await app.click('guild Club'); }
        const shot = async (what) => {
          await app.move([600, 40]);
          await rest(what === 'stage' || what === 'large' ? 3300 : 500);
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          await app.picture(native, { moves: true });
          execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+32`, '+repage', native]);
          console.log(`  ${PARTS[what]}, ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        };
        await outside('lounge');
        await app.place(cats('here'));
        await shot('out');
        await app.click('join-voice');
        await app.place(ours('here'));
        await app.place('call-camera');
        await app.click('mute');
        await shot('in');
        await presses(cat, 'Turn on camera');
        await app.place(cats('seen'));
        await shot('cameras');
        await shares(ben);
        await app.click(`watch ${ben.name}`);
        await app.place('stage-screen');
        await shot('stage');
        await app.click(cats('seen'));
        await app.place('stage-camera');
        await app.place('small-screen');
        await shot('large');
        await app.click('small-screen');
        await app.place('stage-screen');
        await app.move('stage-screen');
        await app.click('stage-out');
        await app.place('bring-back');
        await app.place('other stage-screen');
        await app.front();
        await shot('away');
        await app.click('voice-leave');
        await app.place('join-voice');
      }
      return;
    }

    // ---- outside, and in
    await outside('lounge');
    await app.place(bens('here'));
    check(!app.has('voice-leave') && !app.has('call-camera'), 'outside: everybody is seen, and there is a way in');
    await app.click(`tile here ${ben.name}`, 3);
    await rest(400);
    check(!app.has('volume-menu'), "whom we don't hear can't be made louder");
    await app.click('join-voice');
    await app.place('voice-leave');
    await app.place(ours('here'));
    ok('pressed: we are among them');
    await app.click(ours('here'));
    await rest(300);
    check(!app.has('volume-menu'), 'nobody sets how loud they are themselves');
    const by = async (tile) => { const [x, y, , height] = await app.place(tile); return [Math.round(x + 14), Math.round(y + height / 2)]; };
    await app.click(await by(bens('here')));
    await app.place('volume-menu');
    await app.key('Escape');
    await app.gone('volume-menu');
    await app.click(bens('here'), 3);
    await app.place('volume-menu');
    await app.key('Escape');
    await app.click(`picture on tile ${ben.name}`);
    await app.place('card');
    check(!app.has('volume-menu'), 'a tile is how loud they are, and its picture their card');
    await app.key('Escape');
    await app.gone('card');
    const { page } = ben;
    await page.click('.voice-view-controls button[aria-label="Unmute"]');
    await app.place(bens('talking'));
    await app.picture(join(out, 'talking.png'), { moves: true });
    await presses(ben, 'Mute');
    await app.place(bens('here'));
    ok('who talks has a ring');

    // ---- cameras
    await app.click('call-camera');
    await app.place(ours('seen'));
    const [, , alone] = await app.place(ours('seen'));
    await presses(cat, 'Turn on camera');
    await app.place(cats('seen'));
    await until('both to fit', async () => (await app.place(ours('seen')))[2] < alone);
    await page.waitForSelector('.voice-view-cameras li:nth-child(2) video', LONG);
    await rest(500);
    await app.picture(join(out, 'two-cameras.png'), { moves: true });
    ok('two cameras are as large as fits, and ben sees both');
    await app.click(cats('seen'));
    await app.place('stage-camera');
    await app.place(cats('large'));
    await app.key('Right');
    await app.place(ours('large'));
    await app.key('Escape');
    await app.gone('stage-camera');
    ok('one is large when pressed, the arrows go on to the next, and Escape is everybody');
    await app.click(cats('seen'), 3);
    await app.place('volume-menu');
    await app.key('Escape');
    await app.gone('volume-menu');
    ok('a right click on one is how loud they are');
    await app.doubleClick(cats('seen'));
    await until('all of the window', async () => (await app.place('stage'))[2] === SIZE.width);
    await app.key('Escape');
    await until('its place', async () => (await app.place('stage'))[2] < SIZE.width);
    await app.key('Escape');
    await app.gone('stage-camera');
    ok('twice: all of the screen');

    // ---- screens
    await shares(ben);
    await app.click(`watch ${ben.name}`);
    await app.place('stage-screen');
    check(!app.has(`watch ${ben.name}`) && !app.has('volume-menu'), 'watched, it is large');
    await app.click('channel general');
    await app.place('corner');
    await app.click('call-title');
    await app.gone('corner');
    await app.place('stage-screen');
    ok('elsewhere it comes along in the corner, and back here it is large again');
    await app.click(cats('seen'));
    await app.place('small-screen');
    await app.move('small-screen');
    await app.click('small-screen-stop');
    await app.gone('small-screen');
    await app.place('stage-camera');
    ok('small beside a large camera, and closed there');
    await app.key('Escape');
    await presses(ben, 'Stop sharing your screen');
    await app.gone(`watch ${ben.name}`);
    rmSync(seen);
    await app.place('camera-trouble');
    await app.picture(join(out, 'trouble.png'), { moves: true });
    ok("our camera's unplugged: it's said");
    copyFileSync(kept, seen);

    await app.click('voice-leave');
    await app.place('join-voice');
    await until('us to be out of it', async () => !(await inside(lounge)).some((one) => one.user_id === ann.id));
    ok('left again');

    // ---- more than there's room for
    isCrowded = true;
    app = await start();
    await app.click('guild Club');
    await app.click('channel crowd');
    await app.place('voice-page');
    const top = async (who) => (await app.place(`tile here ${who.name}`))[1];
    const [, from, , high] = await app.place('voice-page');
    check(await top(ben) >= from && await top(cat) > from + high, 'a crowd: the first is seen, the last is further down');
    await app.wheel([600, 300], 40);
    await rest(1500);
    await app.picture(join(out, 'crowd.png'), { moves: true });
    await until('the last to be seen', async () => { const [, y, , height] = await app.place(`tile here ${cat.name}`); return y + height < from + high - 60; });
    await app.picture(join(out, 'crowd.png'), { moves: true });
    ok('and scrolled to');

    isCrowded = false;
    app = await start();
    await app.click('guild Club');

    // ---- where one can't
    await app.click('channel quiet');
    await app.place('voice-deaf');
    ok("without Listen it's said that nobody's heard");
    await outside('empty');
    await app.place('voice-empty');
    await app.move([600, 40]);
    await rest(400);
    await app.picture(join(out, 'empty.png'), { moves: true });
    ok('nobody in it');
    await goes(cat, 'full');
    await app.click('channel full');
    await app.place('voice-trouble');
    await app.click('dismiss-notice');
    await app.gone('call-notice');
    await app.click('join-voice');
    await app.place('call-notice');
    await app.place('voice-trouble');
    await rest(300);
    await app.picture(join(out, 'full.png'), { moves: true });
    ok("full: it's said, and again when it's tried");
    await app.click('channel closed');
    await rest(800);
    check(!app.has('join-voice') && !app.has('voice-leave'), "where we may not go there's no way in");
    await app.picture(join(out, 'closed.png'), { moves: true });
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
