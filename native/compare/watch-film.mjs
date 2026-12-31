// Playing a guild's media server's videos in Watch Together, with the real program and somebody in today's app in Chrome: whether
// both see the same second of it, as it is and converted, and how it looks beside today's when it can't be played. The films get
// brighter each second (jellyfin.mjs), so a picture says where it is.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins.
//   node compare/watch-film.mjs <folder for pictures> [themes, or all] [--pictures | --acting | --real=<kind>,<address>,<name>,<name>]
// --real: only whether both are in step, with a Jellyfin or Emby of e2e/mediacontainers.mjs that has such films by these
// names, the first as it is. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { LOGIN, jellyfin, second } from './jellyfin.mjs';
import { quietRoom } from './room.mjs';
import { LONG } from './sharing.mjs';
import { WEB, asked, startToday } from './today.mjs';
import { standIn } from './youtube.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-watch-film-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const real = process.argv.find((one) => one.startsWith('--real='))?.slice(7).split(',');
const hasPictures = !real && !process.argv.includes('--acting');
const HEIGHT = SIZE.height - 32;
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const { fakeMicArgs, makeFriends, signUp } = await import('../../e2e/helpers.mjs');
const { PERMISSIONS } = await import('../../client/src/utils/permissions.js');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-watch-film-room-'));
const ZOO = 'jNQXAC9IVRw';
/** What ours says of itself to other sites. */
const OURS = 'Mozilla/5.0';

const today = await startToday(fakeMicArgs());
let room;
let site;
let films;
try {
  room = await quietRoom(folder);
  site = await standIn(Number(process.env.E2E_API_PORT) + 8);
  if (!real) films = await jellyfin(Number(process.env.E2E_API_PORT) + 9, { plays: true });
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild } = await bens('POST', 'guilds', { name: 'Club' });
  const { code } = await bens('POST', `guilds/${guild}/invites`, {});
  await asked(ann.page, 'POST', `invites/${code}`);
  const { channels: [general], roles } = await bens('GET', `guilds/${guild}`);
  const everyone = (roles ?? await bens('GET', `guilds/${guild}/roles`)).find((role) => role.is_everyone).id;
  const lounge = (await bens('POST', `guilds/${guild}/channels`, { name: 'lounge', type: 'voice' })).id;
  await bens('PUT', `guilds/${guild}/channels/${lounge}/overrides/role/${everyone}`, { allow: Number(PERMISSIONS.CONTROL_PLAYBACK) + Number(PERMISSIONS.QUEUE_VIDEOS), deny: 0 });
  const PARTY = `guilds/${guild}/channels/${lounge}/watch-party`;
  const party = async () => (await bens('GET', PARTY)).party;
  const adds = async (what) => (await bens('POST', `${PARTY}/queue`, what)).party;
  const plays = async (how) => bens('PUT', `${PARTY}/playback`, { itemId: (await party()).current.id, ...how });
  const skips = async () => bens('POST', `${PARTY}/skip`, { itemId: (await party()).current.id });
  const goes = async (one) => {
    await one.page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await one.page.click('.guild-channel-link:has-text("lounge")', LONG);
    await one.page.waitForSelector('.voice-view-controls .watch-party-toggle', LONG);
    if (await one.page.isVisible('.voice-view-controls button[aria-label="Mute"]')) await one.page.click('.voice-view-controls button[aria-label="Mute"]');
  };
  const [kind, url] = real ?? [LOGIN.kind, films.url];
  await bens('PUT', `guilds/${guild}/media-server`, { ...LOGIN, kind, url });
  await site.today(ben, '');
  await goes(ben);
  let [plain, turned] = ['plain', 'turned'];
  if (real) {
    const finds = async (name) => (await bens('GET', `${PARTY}/media-search?q=${encodeURIComponent(name)}`)).results.find((one) => one.title === name).media_id;
    [plain, turned] = [await finds(real[2]), await finds(real[3])];
  }
  ok('a guild with a voice channel and a media server');

  // ---- today's, before the program is in the channel: it's the same person
  const PARTS = { film: 'a film', trouble: "one that can't be played" };
  /** Its own window comes with the last piece. */
  const LATER = '.watch-party-controls button[aria-label="Pop out"], .guild-events-button, .guild-menu-item:has(.fa-trophy) { display: none !important; }';
  if (hasPictures) {
    const { page } = ann;
    await site.today(ann);
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
    await goes(ann);
    await page.addStyleTag({ content: LATER });
    const shoots = async (what) => {
      await page.evaluate(() => document.activeElement?.blur());
      await page.mouse.move(600, 5);
      for (const theme of themes) {
        await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
        await rest(400);
        await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      }
    };
    await page.click('.watch-party-toggle');
    await adds({ mediaId: plain });
    await page.waitForSelector('.watch-party-video');
    await plays({ playing: false, position: 20.5 });
    await rest(2500);
    await shoots('film');
    await skips();
    films.breaks('films');
    await adds({ mediaId: turned });
    await page.waitForSelector('.watch-party-media-error', { timeout: 20000 });
    await plays({ playing: false, position: 20.5 });
    await rest(500);
    await page.waitForSelector('.watch-party-media-error', { timeout: 20000 });
    await shoots('trouble');
    films.breaks(false);
    await skips();
    ok("today's pictures");
  }
  await ann.page.goto(`${WEB}/friends`);

  // ---- the program
  const env = { ...room.env, ...site.env, VOICAW_DRIVE_OUTSIDE: '1' };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':97', theme: themes[0], env }, async (first, { mine, start }) => {
    let app = first;
    const comes = async () => { await app.click('guild Club'); await app.place('message-box'); await rest(300); await app.click('channel lounge'); await app.place('watch-together'); await app.place(`tile here ${ann.name}`); };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await comes();
    await app.click('call-mute');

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
        await adds({ mediaId: plain });
        await app.place('party-player');
        await plays({ playing: false, position: 20.5 });
        await rest(2500);
        await shot('film');
        await skips();
        films.breaks('films');
        await adds({ mediaId: turned });
        await app.place('party-again');
        await plays({ playing: false, position: 20.5 });
        await rest(500);
        await app.place('party-again');
        await shot('trouble');
        films.breaks(false);
        await skips();
      }
      return;
    }

    /** Which second is on in a picture, at this place in it. */
    const reads = (path, [x, y, width, height]) => {
      const at = `${Math.round(x + width / 2)},${Math.round(y + height / 2)}`;
      const [red, green, blue] = execFileSync('convert', [path, '-depth', '8', '-format', `%[fx:round(255*p{${at}}.r)] %[fx:round(255*p{${at}}.g)] %[fx:round(255*p{${at}}.b)]`, 'info:']).toString().split(' ').map(Number);
      return Math.max(red, green, blue) - Math.min(red, green, blue) < 6 && green > 4 ? second(green) : null;
    };
    const ours = async () => { const path = join(out, 'now-native.png'); await app.picture(path, { moves: true }); return reads(path, await app.place('party-stage')); };
    const theirs = async () => { const path = join(out, 'now-today.png'); await ben.page.screenshot({ path }); const box = await ben.page.locator('.watch-party-stage').boundingBox(); return reads(path, [box.x, box.y, box.width, box.height]); };
    const expected = async () => { const { party: now, server_time: time } = await bens('GET', PARTY); return now.position + (now.playing ? Math.max(0, time - now.updated_at) / 1000 : 0); };
    /** Around the 30 seconds after which they look the same again. */
    const off = (one, other) => (one === null ? Infinity : Math.abs(((one - other) % 30 + 45) % 30 - 15));
    /** Both show the second that's meant. While it plays, one may be 2 off. */
    const inStep = async (what) => {
      let last;
      await until(what, async () => {
        const looked = [];
        for (const look of [ours, theirs]) { const before = await expected(); looked.push([await look(), (before + await expected()) / 2]); }
        last = looked.map(([is, meant]) => `${is} (${meant.toFixed(1)})`);
        const { playing } = await party();
        return looked.every(([is, meant]) => (playing ? off(is, meant - 0.5) <= 2.6 : is === Math.floor(meant) % 30));
      }, 25000).catch((error) => { throw new Error(`Not in step: ${what}: ${last}`, { cause: error }); });
      ok(`${what}: ours ${last[0]}, today's ${last[1]}`);
    };
    const asks = () => (films ? films.gave.filter(([, who]) => who === OURS).map(([name]) => name) : []);

    await adds({ mediaId: plain });
    await app.place('party-player');
    await inStep('as it is, both see the same second');
    await until('it to be heard', async () => await room.loudest(700) > 0.01, 15000);
    ok('and it is heard');
    await plays({ playing: false, position: 40.5 });
    await inStep('paused at another point');
    await rest(700);
    await inStep('and it stays there');
    await app.click('party-play');
    await until('it to go on', async () => (await party()).playing);
    await inStep('pressed to go on: for both');
    await plays({ position: 12 });
    await inStep('back to an earlier one');
    if (!real) {
      await app.click('party-mute');
      await until('silence', async () => await room.loudest(500) < 0.002, 8000);
      await app.click('party-mute');
      await until('it to be heard', async () => await room.loudest(500) > 0.01, 8000);
      await app.click('call-deafen');
      await until('silence', async () => await room.loudest(500) < 0.002, 8000);
      await app.click('call-deafen');
      await until('it to be heard', async () => await room.loudest(500) > 0.01, 8000);
      ok('silenced, and while deafened');
      await app.click('channel general');
      await app.gone('party-player');
      check(await room.loudest(700) > 0.01, 'elsewhere it goes on');
      await app.click('channel lounge');
      await app.place('party-player');
      await inStep('and is in step back here');
    }

    await adds({ mediaId: turned });
    await skips();
    await inStep('one that is converted');
    await until('it to be heard', async () => await room.loudest(700) > 0.01, 15000);
    ok('and it is heard');
    let seen = asks().length;
    await plays({ position: 48 });
    await inStep('far on in it');
    const pieces = asks().slice(seen).map((name) => Number.parseInt(name, 10));
    if (films) check(pieces.includes(16) && !pieces.some((one) => one > 11 && one < 16), `only what is from there on was asked for: ${pieces}`);
    await plays({ position: 5 });
    await inStep('and back to its start');
    await plays({ playing: false, position: 33.5 });
    await inStep('paused elsewhere');
    if (real) return;

    await plays({ playing: true, position: 30 });
    app = await start();
    seen = asks().length;
    await comes();
    await app.place('party-player');
    await inStep('who comes later sees what the others do');
    const first3 = asks().slice(seen).map((name) => Number.parseInt(name, 10)).filter((one) => one >= 0);
    check(Math.min(...first3) >= 9, `and nothing from before that was asked for: ${first3}`);

    await skips();
    films.breaks('playing');
    await adds({ mediaId: plain });
    await app.place('party-again');
    await app.picture(join(out, 'refused.png'), { moves: true });
    films.breaks('films');
    await app.click('party-again');
    await rest(1500);
    await app.place('party-again');
    ok("its server won't say how it's played, or doesn't have it: said");
    films.breaks(false);
    await app.click('party-again');
    await app.gone('party-again');
    await ben.page.click('.watch-party-media-error button');
    await inStep('pressed to try again');
    await adds({ videoId: ZOO });
    seen = site.did.length;
    await skips();
    await until("YouTube's player to open", () => site.did.slice(seen).some(([what]) => what === 'opened'), 40000);
    await adds({ mediaId: turned });
    await skips();
    await inStep("after one of YouTube's, ours again");
    await plays({ position: 58 });
    await app.place('party-empty');
    ok('at its end it is over, for both');
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  films?.close();
  site?.close();
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
