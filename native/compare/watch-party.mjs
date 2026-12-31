// Watch Together on a voice channel's page, with the real program and somebody in today's app in Chrome: the panel and the player's
// controls beside today's, and whether its player is told what it should be, with a stand-in for YouTube's.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins, and the internet: the server asks YouTube
// what a video's called.
//   node compare/watch-party.mjs <folder for pictures> [themes, or all] [--pictures | --acting | --youtube]
// --pictures: only those. --acting: only what it does. --youtube: only whether YouTube's own player follows. Two at once:
// DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { LONG } from './sharing.mjs';
import { WEB, asked, startToday } from './today.mjs';
import { LASTS, standIn } from './youtube.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-watch-party-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const [isActing, isReal] = ['--acting', '--youtube'].map((one) => process.argv.includes(one));
const hasPictures = !isActing && !isReal;
const HEIGHT = SIZE.height - 32;
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const { fakeMicArgs, makeFriends, signUp } = await import('../../e2e/helpers.mjs');
const { PERMISSIONS } = await import('../../client/src/utils/permissions.js');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-watch-party-room-'));
const [ZOO, RICK] = ['jNQXAC9IVRw', 'dQw4w9WgXcQ'];

const today = await startToday(fakeMicArgs());
let room;
let site;
try {
  room = await quietRoom(folder);
  site = await standIn(Number(process.env.E2E_API_PORT) + 8);
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild } = await bens('POST', 'guilds', { name: 'Club' });
  const { code } = await bens('POST', `guilds/${guild}/invites`, {});
  await asked(ann.page, 'POST', `invites/${code}`);
  // Ann may do as she likes with what's on.
  const { channels: [general], roles } = await bens('GET', `guilds/${guild}`);
  const everyone = (roles ?? await bens('GET', `guilds/${guild}/roles`)).find((role) => role.is_everyone).id;
  const lounge = (await bens('POST', `guilds/${guild}/channels`, { name: 'lounge', type: 'voice' })).id;
  await bens('PUT', `guilds/${guild}/channels/${lounge}/overrides/role/${everyone}`, { allow: Number(PERMISSIONS.CONTROL_PLAYBACK) + Number(PERMISSIONS.QUEUE_VIDEOS), deny: 0 });
  const PARTY = `guilds/${guild}/channels/${lounge}/watch-party`;
  const party = async () => (await bens('GET', PARTY)).party;
  const adds = async (videoId) => (await bens('POST', `${PARTY}/queue`, { videoId })).party;
  const plays = async (how) => bens('PUT', `${PARTY}/playback`, { itemId: (await party()).current.id, ...how });
  const skips = async () => bens('POST', `${PARTY}/skip`, { itemId: (await party()).current.id });
  const goes = async (one) => {
    await one.page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await one.page.click('.guild-channel-link:has-text("lounge")', LONG);
    await one.page.waitForSelector('.voice-view-controls .watch-party-toggle', LONG);
    if (await one.page.isVisible('.voice-view-controls button[aria-label="Mute"]')) await one.page.click('.voice-view-controls button[aria-label="Mute"]');
  };
  // His player never answers: whoever says how long a video is, it's the program.
  await site.today(ben, hasPictures ? undefined : '');
  await goes(ben);
  ok('a guild with a voice channel');

  // ---- today's, before the program is in the channel: it's the same person
  const PARTS = { banner: 'from outside', empty: 'nothing on', on: "something's on", playing: 'playing', wide: 'without the members', none: 'after the last' };
  const MEMBERS = 'button:is([aria-label="Hide member list"], [aria-label="Show member list"])';
  /** Then nothing moves between two pictures. */
  const stands = async (at) => { await plays({ playing: false, position: at }); };
  /** What comes with the next pieces: adding videos, the queue, what happened and its own window. */
  const LATER = `.watch-party-add, .watch-party-side > .watch-party-label, .watch-party-side > .watch-party-note, .watch-party-queue, .watch-party-side > :is(.watch-party-activity, details),
    .watch-party-controls button[aria-label="Pop out"], .guild-events-button, .guild-menu-item:has(.fa-trophy) { display: none !important; }`;
  let shoots;
  if (hasPictures) {
    const { page } = ann;
    await site.today(ann);
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
    await goes(ann);
    await page.addStyleTag({ content: LATER });
    shoots = async (what, before = async () => {}) => {
      for (const theme of themes) {
        await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
        await before();
        await page.mouse.move(600, 5);
        await rest(700);
        await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      }
    };
    await page.click('.watch-party-toggle');
    await page.waitForSelector('.watch-party-empty');
    await page.evaluate(() => document.activeElement?.blur());
    await shoots('empty');
    await adds(ZOO);
    await page.waitForSelector('.watch-party-player.docked iframe');
    await until("the video's length", async () => (await party()).current.duration === LASTS);
    await stands(205);
    await rest(1500);
    await shoots('on');
    await page.click(MEMBERS);
    await rest(500);
    await shoots('wide');
    await page.click(MEMBERS);
    await shoots('playing', () => plays({ playing: true, position: 300 }));
    await skips();
    await page.waitForSelector('.watch-party-empty');
    await shoots('none');
    await adds(ZOO);
    await page.waitForSelector('.watch-party-player.docked iframe');
    await stands(205);
    await page.click('.voice-view-controls .leave');
    await page.waitForSelector('.watch-party-banner');
    await shoots('banner');
    await skips();
    ok("today's pictures");
  }
  await ann.page.goto(`${WEB}/friends`);

  // ---- the program
  let isBarred = false;
  const change = (path, said) => {
    if (isBarred && said?.channels) for (const one of said.channels) if (one.my_permissions != null) one.my_permissions = Number(BigInt(one.my_permissions) & ~BigInt(PERMISSIONS.CONTROL_PLAYBACK | PERMISSIONS.QUEUE_VIDEOS));
  };
  const env = { ...room.env, ...(isReal ? {} : site.env) };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':95', theme: themes[0], env, change }, async (first, { mine, start }) => {
    let app = first;
    const looks = async () => { await app.click('guild Club'); await app.place('message-box'); await rest(300); };
    const comes = async () => { await looks(); await app.click('channel lounge'); await app.place('watch-together'); await app.place(`tile here ${ann.name}`); };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await comes();
    await app.click('call-mute');

    /** What the player was told since the last time, until there's one that `is`. Starting it can take long, off a busy disk. */
    let seen = 0;
    const told = async (what, is) => {
      let found;
      await until(what, () => { found = site.did.slice(seen).find(is); return found; }, 40000).catch(() => { throw new Error(`Not told: ${what}, but ${JSON.stringify(site.did.slice(seen))}`); });
      seen = site.did.length;
      return found;
    };
    if (hasPictures) {
      for (const theme of themes) {
        if (theme !== themes[0]) { mine.wear(theme, { muting: { is_muted: true } }); app = await start(); await comes(); }
        const shot = async (what) => {
          await app.move([600, 40]);
          await rest(700);
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          await app.picture(native, { moves: true });
          execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+32`, '+repage', native]);
          console.log(`  ${PARTS[what]}, ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        };
        await app.click('watch-together');
        await app.place('party-empty');
        await shot('empty');
        await adds(ZOO);
        await app.place('party-player');
        await until("the video's length", async () => (await party()).current.duration === LASTS);
        await told('to open', ([what]) => what === 'opened');
        await stands(205);
        await told('to be there', ([what, to]) => what === 'seekTo' && to === 205);
        await rest(1200);
        await shot('on');
        await app.click('show-members');
        await rest(500);
        await shot('wide');
        await app.click('show-members');
        await plays({ playing: true, position: 300 });
        await told('to play', ([what]) => what === 'playVideo');
        await shot('playing');
        await skips();
        await app.place('party-empty');
        await shot('none');
        await adds(ZOO);
        await app.place('party-player');
        await stands(205);
        await app.click('voice-leave');
        await app.place('party-banner');
        await shot('banner');
        await skips();
      }
      return;
    }

    const near = (one, other, by = 1.5) => Math.abs(one - other) <= by;

    if (isReal) {
      await adds(ZOO);
      await app.place('party-player');
      await until("YouTube's own player to say how long it is", async () => near((await party()).current.duration, 19), 30000);
      ok("YouTube's own player answers");
      await plays({ playing: false, position: 12 });
      await rest(2500);
      const still = async (name) => { const path = join(out, `${name}.png`); await app.picture(path, { moves: true }); return path; };
      const [x, y, width, height] = await app.place('party-stage');
      const seen = (path) => execFileSync('convert', [path, '-crop', `${Math.round(width)}x${Math.round(height)}+${Math.round(x)}+${Math.round(y)}`, '+repage', '-format', '%#', 'info:']).toString();
      const [one, two] = [seen(await still('youtube-still')), (await rest(800), seen(await still('youtube-still-2')))];
      check(one === two, 'paused, it stands still');
      await plays({ playing: true, position: 3 });
      await rest(2500);
      const [three, four] = [seen(await still('youtube-plays')), (await rest(800), seen(await still('youtube-plays-2')))];
      check(three !== four, 'and it plays on');
      await until('it to be heard', async () => await room.loudest(1000) > 0.01);
      ok('and is heard');
      return;
    }

    check(!site.did.length, 'nothing of YouTube while nothing is on');
    const item = (await adds(ZOO)).current.id;
    await app.place('party-player');
    const [, address] = await told('to open', ([what]) => what === 'opened');
    check(address.startsWith(`/embed/${ZOO}?`) && address.includes('autoplay=1'), "somebody adds a video: YouTube's player opens on it");
    await until("the video's length", async () => (await party()).current.duration === LASTS);
    ok('and says how long it is');
    const since = Date.now();
    await plays({ playing: false, position: 100 });
    await told('to pause', ([what]) => what === 'pauseVideo');
    check(Date.now() - since < 1000, `it pauses at once: after ${Date.now() - since} ms`);
    await rest(1500);
    check(near(site.did.findLast(([what]) => what === 'seekTo')?.[1], 100, 0.1), 'somebody pauses at another point: so does it');
    seen = site.did.length;
    await app.click('party-play');
    await until('it to go on', async () => (await party()).playing);
    await told('to play', ([what]) => what === 'playVideo');
    ok('pressed to go on: for everybody');

    // The bar is wider without "paused" beside it.
    await rest(500);
    const [x, y, width, height] = await app.place('party-along');
    await app.drag([x + width / 4, y + height / 2], [x + width / 2, y + height / 2], 300);
    await until('the others to follow', async () => near((await party()).position, LASTS / 2, 10));
    await told('to follow', ([what, to]) => what === 'seekTo' && near(to, LASTS / 2, 12));
    ok('dragged along: everybody goes there, once it is let go');
    await app.key('Right');
    const { position } = await party();
    await rest(700);
    check(near((await party()).position, position, 8), 'and an arrow key goes a second further');

    seen = site.did.length;
    await app.click('party-mute');
    await told('to be silent', ([what]) => what === 'mute');
    await app.click('party-mute');
    await told('to be heard', ([what, to]) => what === 'setVolume' && to === 100);
    const [vx, vy, vw, vh] = await app.place('party-volume');
    await app.click([vx + vw / 2, vy + vh / 2]);
    await told('to be half as loud', ([what, to]) => what === 'setVolume' && near(to, 50, 3));
    await app.click('call-deafen');
    await told('to be silent', ([what]) => what === 'mute');
    await app.click('call-deafen');
    await told('to be heard again', ([what, to]) => what === 'setVolume' && near(to, 50, 3));
    ok('silenced, half as loud, and silent while deafened: only here');

    await app.click('party-stage');
    await rest(400);
    check(!site.did.some(([what]) => what === 'pressed' || what === 'key'), "YouTube's own player can't be pressed");
    await app.click('party-full');
    await rest(1200);
    const [, , wide] = await app.place('party-player');
    check(wide >= SIZE.width, 'full screen: with its controls, over everything');
    // Its far corner is as black as nothing at all.
    execFileSync('import', ['-display', app.display, '-window', 'root', join(out, 'full.png')]);
    await app.key('Escape');
    await rest(800);
    check((await app.place('party-player'))[2] < SIZE.width, 'and back');
    await app.doubleClick('party-stage');
    await until('full screen again', async () => (await app.place('party-player'))[2] >= SIZE.width);
    await rest(500);
    await app.doubleClick('party-stage');
    await until('it to be back', async () => (await app.place('party-player'))[2] < SIZE.width);
    ok('the same by pressing twice on the video');

    await adds(RICK);
    seen = site.did.length;
    await app.click('party-skip');
    await told('to load the next', ([what, given]) => what === 'loadVideoById' && given.videoId === RICK);
    check((await party()).current.id !== item, 'skipped: the next one is loaded, for everybody');
    check(!site.did.slice(seen).some(([what]) => what === 'opened'), 'in the same player');

    await app.click('channel general');
    await app.gone('party-player');
    await app.click('channel lounge');
    await app.place('party-player');
    check(!site.did.slice(seen).some(([what]) => what === 'opened'), 'elsewhere it goes on, and is there again back here');

    await app.click('party-skip');
    await app.place('party-empty');
    check(app.has('close-party') && !app.has('party-player'), 'after the last one the panel stays, and can be closed');
    await app.click('close-party');
    await app.gone('watch-party');
    await app.click('watch-together');
    await app.place('party-empty');
    await app.click('watch-together');
    await app.gone('watch-party');
    ok('and opened and closed by its button');

    await adds(ZOO);
    await app.place('party-player');
    await app.click('voice-leave');
    await app.place('party-banner');
    check(!app.has('party-player'), 'left: only that something is on there');
    await app.picture(join(out, 'banner.png'), { moves: true });

    mine.wear(themes[0], { muting: { is_muted: true }, privacy: { youtube: false } });
    seen = site.did.length;
    app = await start();
    await comes();
    await app.place('watch-here');
    await app.picture(join(out, 'consent.png'), { moves: true });
    await rest(700);
    check(site.did.length === seen, "without YouTube's videos by themselves, it isn't asked for anything");
    await app.click('watch-here');
    await told('to open', ([what]) => what === 'opened');
    ok('until that is pressed');

    site.lets(false);
    mine.wear(themes[0], { muting: { is_muted: true } });
    app = await start();
    await comes();
    await app.place('start-party');
    ok("one that doesn't start by itself has to be pressed");
    seen = site.did.length;
    site.lets(true);
    await app.click('start-party');
    await told('to play', ([what]) => what === 'playVideo' || what === 'loadVideoById');
    await app.gone('start-party');
    ok('then it plays');

    isBarred = true;
    mine.wear(themes[0], { muting: { is_muted: true } });
    app = await start();
    await comes();
    await app.place('party-mute');
    check(!app.has('party-play') && !app.has('party-skip'), 'without the permission there is nothing to press but how loud it is');
    const before = (await party()).position;
    await app.click('party-along');
    await rest(600);
    check((await party()).position === before, 'nor can it be moved along');
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  site?.close();
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
