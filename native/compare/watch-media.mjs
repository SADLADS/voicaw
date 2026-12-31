// The guild's media server in Watch Together, with the real program and somebody in today's app in Chrome: searching it, a show's
// episodes, its links and its videos in the queue, beside today's. The server is a stand-in (jellyfin.mjs).
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins, and the internet for YouTube.
//   node compare/watch-media.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// --pictures: only those. --acting: only what it does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { LOGIN, jellyfin } from './jellyfin.mjs';
import { quietRoom } from './room.mjs';
import { LONG } from './sharing.mjs';
import { WEB, asked, startToday } from './today.mjs';
import { standIn } from './youtube.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-watch-media-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const hasPictures = !process.argv.includes('--acting');
const HEIGHT = SIZE.height - 32;
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const { fakeMicArgs, makeFriends, signUp } = await import('../../e2e/helpers.mjs');
const { PERMISSIONS } = await import('../../client/src/utils/permissions.js');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-watch-media-room-'));
const ZOO = 'jNQXAC9IVRw';
/** The program asks nobody on this computer for pictures, as the stand-in is: they're one of YouTube's, in both apps. */
const pictures = (said) => { for (const one of said.results ?? []) if (one.image_url) one.image_url = `https://i.ytimg.com/vi/${ZOO}/mqdefault.jpg`; };

const today = await startToday(fakeMicArgs());
let room;
let site;
let films;
try {
  room = await quietRoom(folder);
  site = await standIn(Number(process.env.E2E_API_PORT) + 8);
  films = await jellyfin(Number(process.env.E2E_API_PORT) + 9);
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const { id: guild } = await bens('POST', 'guilds', { name: 'Club' });
  const { code } = await bens('POST', `guilds/${guild}/invites`, {});
  await asked(ann.page, 'POST', `invites/${code}`);
  const { channels: [general], roles } = await bens('GET', `guilds/${guild}`);
  const everyone = (roles ?? await bens('GET', `guilds/${guild}/roles`)).find((role) => role.is_everyone).id;
  const lounge = (await bens('POST', `guilds/${guild}/channels`, { name: 'lounge', type: 'voice' })).id;
  const lets = (...what) => bens('PUT', `guilds/${guild}/channels/${lounge}/overrides/role/${everyone}`, { allow: what.reduce((all, one) => all + Number(PERMISSIONS[one]), 0), deny: 0 });
  await lets('CONTROL_PLAYBACK', 'QUEUE_VIDEOS', 'MANAGE_QUEUE');
  const PARTY = `guilds/${guild}/channels/${lounge}/watch-party`;
  const party = async () => (await bens('GET', PARTY)).party;
  const adds = async (what) => bens('POST', `${PARTY}/queue`, what);
  const ends = async () => { for (let now = await party(); now; now = await party()) await bens('POST', `${PARTY}/skip`, { itemId: now.current.id }); };
  /** The same each time: one of YouTube's that stands still, a film and an episode after it. */
  const fills = async () => {
    await ends();
    for (const one of [{ videoId: ZOO }, { mediaId: 'film' }, { mediaId: 'episode2' }]) await adds(one);
    await bens('PUT', `${PARTY}/playback`, { itemId: (await party()).current.id, playing: false, position: 5 });
  };
  const titles = async () => ((await party())?.queue ?? []).map((item) => item.media_id ?? item.video_id).join();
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
  const PARTS = { found: 'what a search found', show: "a show's episodes", queue: 'what comes next' };
  const MEMBERS = 'button:is([aria-label="Hide member list"], [aria-label="Show member list"])';
  /** Its own window comes with the last piece. */
  const LATER = '.guild-events-button, .guild-menu-item:has(.fa-trophy) { display: none !important; }';
  if (hasPictures) {
    const { page } = ann;
    await site.today(ann);
    await page.route(/\/watch-party\/media-/, async (route) => {
      const answer = await route.fetch();
      const said = await answer.json();
      pictures(said);
      await route.fulfill({ response: answer, json: said });
    });
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
    await goes(ann);
    await page.addStyleTag({ content: LATER });
    await page.click(MEMBERS);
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
    await page.fill('.watch-party-add input', 'weather');
    await page.keyboard.press('Enter');
    await page.waitForSelector('.watch-party-result:nth-child(4)');
    await rest(800);
    await shoots('found');
    await page.click('button[aria-label="Episodes of Weather"]');
    await page.waitForSelector('text=The Storm');
    await rest(500);
    await shoots('show');
    await page.click('button[aria-label="Close the search results"]');
    await page.fill('.watch-party-add input', '');
    await fills();
    await page.waitForSelector('.watch-party-item:nth-child(2)');
    await rest(1500);
    await shoots('queue');
    ok("today's pictures");
  }
  await ann.page.goto(`${WEB}/friends`);
  await ends();

  // ---- the program
  const env = { ...room.env, ...site.env };
  const change = (path, said) => { if (path.includes('/watch-party/media-')) pictures(said); };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96', theme: themes[0], env, change }, async (first, { mine, start }) => {
    let app = first;
    const comes = async () => {
      await app.click('guild Club');
      await app.place('message-box');
      await rest(300);
      await app.click('channel lounge');
      await app.place('watch-together');
      await app.place(`tile here ${ann.name}`);
    };
    const looksFor = async (words) => { await app.click('party-box'); await app.type(words); await app.key('Return'); };
    const empties = async () => { await app.tripleClick('party-box'); await app.key('BackSpace'); };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await comes();
    await app.click('call-mute');
    // Then there's room for it beside the player.
    await app.click('show-members');
    await rest(500);

    if (hasPictures) {
      for (const theme of themes) {
        if (theme !== themes[0]) { await ends(); mine.wear(theme, { muting: { is_muted: true }, hides_guild_members: true }); app = await start(); await comes(); await rest(500); }
        const shot = async (what) => {
          await app.move([600, 40]);
          await rest(700);
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          await app.picture(native, { moves: true });
          execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+32`, '+repage', native]);
          console.log(`  ${PARTS[what]}, ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        };
        await app.click('watch-together');
        await app.place('party-sources');
        await rest(300);
        await looksFor('weather');
        await app.place('add song');
        await rest(800);
        await shot('found');
        await app.click('add show');
        await app.place('add episode2');
        await rest(500);
        await shot('show');
        await app.click('close-search');
        await empties();
        const seen = site.did.length;
        await fills();
        await app.place('queued The Storm');
        await until('the player', () => site.did.slice(seen).some(([what, address]) => what === 'pauseVideo' || what === 'seekTo' || (what === 'opened' && !address.includes('autoplay=1'))), 40000);
        await rest(1200);
        await shot('queue');
      }
      return;
    }

    await app.click('watch-together');
    await app.place('party-sources');
    await rest(300);
    await looksFor('weather');
    await app.place('add film');
    ok("words are searched for on the guild's server");
    await app.click('add show');
    await app.place('add episode2');
    ok('a show opens to its episodes');
    await app.click('add episode2');
    await until('it to be on', async () => (await party())?.current.media_id === 'episode2');
    ok("an episode pressed with nothing on: it's on");
    await app.place('party-now');
    await rest(400);
    await app.picture(join(out, 'on.png'), { moves: true });
    await app.click('found-back');
    await app.place('add film');
    ok('back to what was found');
    await app.click('add film');
    await until('it to come next', async () => await titles() === 'film');
    ok('a film comes next');
    await app.click('close-search');
    await app.gone('party-results');
    await empties();
    await app.type(`${films.url}/web/#/details?id=song&serverId=x`);
    await app.key('Return');
    await until('it to be added', async () => await titles() === 'film,song');
    await rest(300);
    ok("a link to the server's own page: added");
    await app.type('http://127.0.0.1:1/web/#/details?id=song');
    await app.key('Return');
    await app.place('party-trouble');
    await rest(400);
    await app.picture(join(out, 'refused.png'), { moves: true });
    ok('to another server: refused');
    await empties();
    await app.type('nothing');
    await app.key('Return');
    await app.place('found-none');
    ok('found nothing: said');
    await app.click('close-search');
    await empties();
    films.breaks(true);
    await app.type('weather');
    await app.key('Return');
    await app.place('party-trouble');
    await app.gone('party-results');
    films.breaks(false);
    await app.key('Return');
    await app.place('add show');
    films.breaks(true);
    await app.click('add show');
    await app.place('party-trouble');
    await app.place('add film');
    films.breaks(false);
    ok("it doesn't answer: said, and what was found is still there");
    await app.click('close-search');
    await app.gone('party-results');
    await app.click('from-youtube');
    await empties();
    await app.type('me at the zoo');
    await app.key('Return');
    await app.place('party-results');
    await until('YouTube to answer', () => !app.has('add film') && (app.has(`add ${ZOO}`) || app.has('found-none') || app.has('party-trouble')), 15000);
    check(app.has(`add ${ZOO}`), 'or on YouTube, once that is chosen');
    await bens('DELETE', `guilds/${guild}/media-server`);
    await app.gone('party-sources');
    ok("the guild's server is disconnected: there's nothing to choose any more");
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  films?.close();
  site?.close();
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
