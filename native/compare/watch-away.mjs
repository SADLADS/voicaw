// Watch Together away from its channel's page, with the real program and today's app in Chrome: small in the corner, which it shares
// with a call's screens and messages' videos, and in a window of its own. The film gets brighter each second (jellyfin.mjs), so a
// picture says where it is.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins.
//   node compare/watch-away.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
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

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-watch-away-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const hasPictures = !process.argv.includes('--acting');
const BAR = 32;
const HEIGHT = SIZE.height - BAR;
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const { fakeMicArgs, makeFriends, signUp } = await import('../../e2e/helpers.mjs');
const { PERMISSIONS } = await import('../../client/src/utils/permissions.js');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-watch-away-room-'));
const ZOO = 'jNQXAC9IVRw';
const NAME = 'As it is – Watch Together';

const today = await startToday(fakeMicArgs());
let room;
let site;
let films;
try {
  room = await quietRoom(folder);
  site = await standIn(Number(process.env.E2E_API_PORT) + 8);
  films = await jellyfin(Number(process.env.E2E_API_PORT) + 9, { plays: true });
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
  await bens('PUT', `guilds/${guild}/media-server`, { ...LOGIN, url: films.url });
  await site.today(ben, '');
  await goes(ben);
  ok('a guild with a voice channel and a media server');

  // ---- today's, before the program is in the channel: it's the same person
  const PARTS = { corner: 'in the corner', plays: 'playing there', page: 'on its page', note: 'its page while it has a window' };
  const LATER = '.guild-events-button, .guild-menu-item:has(.fa-trophy) { display: none !important; }';
  const has = async (one, what) => until(what, async () => one.page.isVisible(what), 15000);
  if (hasPictures) {
    const { page } = ann;
    await site.today(ann);
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
    await goes(ann);
    await page.addStyleTag({ content: LATER });
    const shoots = async (what, before = async () => {}) => {
      await page.evaluate(() => document.activeElement?.blur());
      await page.mouse.move(600, 5);
      for (const theme of themes) {
        await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
        await before();
        await rest(500);
        await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      }
    };
    await page.click('.watch-party-toggle');
    await adds({ mediaId: 'plain' });
    await has(ann, '.watch-party-video');
    await plays({ playing: false, position: 20.5 });
    await rest(2000);
    await shoots('page');
    await page.click('.guild-channel-link:has-text("general")');
    await has(ann, '.watch-party-player.mini');
    await shoots('corner');
    await shoots('plays', () => plays({ playing: true, position: 20.5 }));
    await plays({ playing: false, position: 20.5 });
    await page.click('.watch-party-player button[aria-label="Go to the voice channel"]');
    await has(ann, '.watch-party-player.docked');
    const [popup] = await Promise.all([page.waitForEvent('popup'), page.click('.watch-party-controls button[aria-label="Pop out"]')]);
    await popup.waitForSelector('.watch-party-video', LONG);
    await rest(2500);
    await popup.screenshot({ path: join(out, 'window-today.png') });
    await shoots('note');
    await skips();
    ok("today's pictures");
  }
  await ann.page.goto(`${WEB}/friends`);

  // ---- the program
  const display = process.env.DRIVE_DISPLAY ?? ':98';
  const env = { ...room.env, ...site.env, VOICAW_DRIVE_OUTSIDE: '1' };
  await used(out, { display, theme: themes[0], env }, async (first, { mine, start }) => {
    let app = first;
    const looks = { ...process.env, DISPLAY: display };
    const isThere = (title) => { try { return execFileSync('xwininfo', ['-name', title], { env: looks, stdio: ['ignore', 'pipe', 'ignore'] }).includes('IsViewable'); } catch { return false; } };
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
          execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+${BAR}`, '+repage', native]);
          console.log(`  ${PARTS[what]}, ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        };
        await app.click('watch-together');
        await app.place('party-empty');
        await adds({ mediaId: 'plain' });
        await app.place('party-player');
        await plays({ playing: false, position: 20.5 });
        await rest(2000);
        await shot('page');
        await app.click('channel general');
        await app.place('corner');
        await app.place('message-box');
        await shot('corner');
        await plays({ playing: true, position: 20.5 });
        await shot('plays');
        await plays({ playing: false, position: 20.5 });
        await app.click('party-open');
        await app.place('party-along');
        await app.click('party-out');
        await app.place('bring-party-back');
        await until('its window', () => isThere(NAME));
        if (theme === themes[0]) { await rest(1500); execFileSync('import', ['-window', NAME, join(out, 'window-native.png')], { env: looks }); }
        await app.front();
        await shot('note');
        await app.click('bring-party-back');
        await app.place('party-player');
        await until('its window to close', () => !isThere(NAME));
        await skips();
      }
      return;
    }

    /** Which second is on in a picture, at this place in it. */
    const reads = (path, x, y) => {
      const at = `${Math.round(x)},${Math.round(y)}`;
      return second(Number(execFileSync('convert', [path, '-depth', '8', '-format', `%[fx:round(255*p{${at}}.g)]`, 'info:']).toString()));
    };
    const pictured = async (window) => { const path = join(out, 'now.png'); execFileSync('import', ['-window', window ?? 'root', path], { env: looks }); return path; };
    const expected = async () => { const { party: now, server_time: time } = await bens('GET', PARTY); return now.position + (now.playing ? Math.max(0, time - now.updated_at) / 1000 : 0); };
    /** `where`: in the main window, or in the middle of that one. */
    const inStep = async (what, window) => {
      let last;
      await until(what, async () => {
        const [x, y, width, height] = window ? execFileSync('identify', ['-format', '0 0 %w %h', await pictured(window)]).toString().split(' ').map(Number) : await app.place('party-stage');
        const is = reads(await pictured(window), x + width / 2, y + height / 2);
        const meant = await expected();
        last = `${is} (${meant.toFixed(1)})`;
        return Math.abs(((is - meant + 0.8) % 30 + 45) % 30 - 15) <= 2.8;
      }, 20000).catch((error) => { throw new Error(`Not in step: ${what}: ${last}`, { cause: error }); });
      ok(`${what}: ${last}`);
    };
    const isHeard = async (is, says) => { await until(says, async () => (await room.loudest(600) > 0.01) === is, 12000); ok(says); };
    const isAt = async (x, y, says) => { await until(says, async () => { const [left, top] = await app.place('corner'); return Math.abs(left - x) < 1 && Math.abs(top - y) < 1; }); ok(says); };
    const HIGH = BAR + 50 + 16;

    // ---- it comes by itself
    await app.click('channel general');
    await app.place('message-box');
    check(!app.has('corner'), 'nothing in the corner while nothing is on');
    await adds({ mediaId: 'plain' });
    await app.place('corner');
    await inStep('somebody puts something on while another page is open: in the corner');
    await isHeard(true, 'and it is heard');
    const files = films.gave.length;
    check(!app.has('party-along') && !app.has('party-volume') && !app.has('party-full'), 'with less to press');
    await app.click('party-play');
    await until('it to stop', async () => !(await party()).playing);
    await app.click('party-play');
    await until('it to go on', async () => (await party()).playing);
    ok('paused and on again there, for everybody');
    const [, , , high] = await app.place('corner');
    const LOW = SIZE.height - high - 16;
    const FAR = SIZE.width - 320 - 16;
    await isAt(FAR, LOW, 'in the lower right corner');
    const [x, y] = await app.place('party-title');
    await app.drag([x + 40, y + 8], [200, 160], 100);
    await isAt(16, HIGH, 'dragged by its title into another');
    await app.drag('party-stage', [900, 600], 100);
    await isAt(FAR, LOW, 'and back by its picture');
    await app.drag('party-close', [300, 300], 100);
    await rest(300);
    await isAt(FAR, LOW, 'but not by its buttons');
    await app.click('party-open');
    await app.gone('corner');
    await app.place('party-along');
    await inStep('back to its page');

    // ---- its window
    await app.click('party-out');
    await app.place('bring-party-back');
    await until('its window', () => isThere(NAME));
    await inStep('in a window of its own', NAME);
    await isHeard(true, 'still heard');
    await app.front();
    await app.click('channel general');
    await app.place('message-box');
    await rest(500);
    check(!app.has('corner'), 'and not in the corner of another page');
    await inStep('while the window goes on', NAME);
    await app.closes(NAME);
    await app.place('corner');
    await until('its window to be gone', () => !isThere(NAME));
    await inStep('its window closed: in the corner again');
    await app.click('party-out');
    await until('its window', () => isThere(NAME));
    check(films.gave.slice(files).filter(([, who]) => who === 'Mozilla/5.0').length < 12, 'all of it with the same player');

    // ---- it's over
    await skips();
    await until('its window to be gone', () => !isThere(NAME));
    check(!app.has('corner'), 'over: its window goes by itself, and nothing is left in the corner');
    await isHeard(false, 'nor heard');
    await adds({ mediaId: 'plain' });
    await app.place('corner');
    await app.click('party-close');
    await app.gone('corner');
    await isHeard(false, 'closed there: gone, and silent');
    await rest(1000);
    check(!app.has('corner') && (await party()).playing, 'the others go on');
    await app.click('channel lounge');
    await app.place('party-player');
    await inStep('until its page is open again');
    await app.doubleClick('party-stage');
    await until('all of the window', async () => (await app.place('party-player'))[2] === SIZE.width);
    await skips();
    await app.gone('party-player');
    await until('the page to be back', () => app.has('party-empty') && app.has('channel lounge'));
    ok('over while it had all of the screen: the page is back');

    // ---- one at a time, whoever's first
    await ben.page.click('.voice-view-controls button[aria-label="Share your screen"]', LONG);
    await ben.page.click('.go-live-dialog button:has-text("Go Live")', LONG);
    await app.click(`watch ${ben.name}`);
    await app.place('stage-screen');
    await app.click('channel general');
    await app.place('corner');
    await app.place('stage-screen');
    await adds({ mediaId: 'plain' });
    await isHeard(true, "somebody's screen has the corner: it is only heard");
    check(!app.has('party-player') && app.has('stage-screen'), 'and not seen');
    await app.click('stage-close');
    await app.place('party-player');
    await inStep('until the corner is free');
    await skips();
    await app.gone('corner');

    // ---- YouTube's
    let seen = site.did.length;
    await adds({ videoId: ZOO });
    await app.place('party-player');
    const told = async (what) => until(`YouTube's player: ${what}`, () => site.did.slice(seen).some(([did]) => did === what), 40000);
    await told('opened');
    await rest(1500);
    seen = site.did.length;
    await app.click('party-out');
    const ITS = async () => (await party()).current.title;
    await until('its window', async () => isThere(`${await ITS()} – Watch Together`));
    await plays({ playing: false, position: 100 });
    await told('pauseVideo');
    await skips();
    check(!site.did.slice(seen).some(([did]) => did === 'opened'), "YouTube's goes into its window without starting again");
    await app.click('call-hang-up').catch(() => {});
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  films?.close();
  site?.close();
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
