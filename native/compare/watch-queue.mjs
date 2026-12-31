// Adding to Watch Together, with the real program and somebody in today's app in Chrome: links, what a search found, the queue and what
// was done, beside today's.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins, and the internet: the server asks YouTube.
//   node compare/watch-queue.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// --pictures: only those. --acting: only what it does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { LONG } from './sharing.mjs';
import { WEB, asked, startToday } from './today.mjs';
import { standIn } from './youtube.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-watch-queue-'));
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
const folder = mkdtempSync(join(tmpdir(), 'voicaw-watch-queue-room-'));
const [ZOO, RICK, BUNNY] = ['jNQXAC9IVRw', 'dQw4w9WgXcQ', 'aqz-KE-bpKQ'];
/** What YouTube finds, for both apps. */
const FOUND = [
  { video_id: ZOO, title: 'Me at the zoo', author: 'jawed', duration: 19, live: false },
  { video_id: BUNNY, title: 'Big Buck Bunny, a film with a rather long name that goes on for more than two lines here', author: 'Blender', duration: 635, live: false },
  { video_id: RICK, title: 'Something live', author: 'Somebody', duration: null, live: true },
];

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
  const { channels: [general], roles } = await bens('GET', `guilds/${guild}`);
  const everyone = (roles ?? await bens('GET', `guilds/${guild}/roles`)).find((role) => role.is_everyone).id;
  const lounge = (await bens('POST', `guilds/${guild}/channels`, { name: 'lounge', type: 'voice' })).id;
  const lets = (...what) => bens('PUT', `guilds/${guild}/channels/${lounge}/overrides/role/${everyone}`, { allow: what.reduce((all, one) => all + Number(PERMISSIONS[one]), 0), deny: 0 });
  await lets('CONTROL_PLAYBACK', 'QUEUE_VIDEOS', 'MANAGE_QUEUE');
  const PARTY = `guilds/${guild}/channels/${lounge}/watch-party`;
  const party = async () => (await bens('GET', PARTY)).party;
  const adds = async (videoId) => bens('POST', `${PARTY}/queue`, { videoId });
  const ends = async () => { for (let now = await party(); now; now = await party()) await bens('POST', `${PARTY}/skip`, { itemId: now.current.id }); };
  /** The same each time: one that stands still, two after it. */
  const fills = async () => {
    await ends();
    for (const one of [ZOO, RICK, BUNNY]) await adds(one);
    await bens('PUT', `${PARTY}/playback`, { itemId: (await party()).current.id, playing: false, position: 5 });
  };
  const titles = async () => ((await party())?.queue ?? []).map((item) => item.video_id).join();
  const goes = async (one) => {
    await one.page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await one.page.click('.guild-channel-link:has-text("lounge")', LONG);
    await one.page.waitForSelector('.voice-view-controls .watch-party-toggle', LONG);
    if (await one.page.isVisible('.voice-view-controls button[aria-label="Mute"]')) await one.page.click('.voice-view-controls button[aria-label="Mute"]');
  };
  await site.today(ben, '');
  await goes(ben);
  ok('a guild with a voice channel');

  // ---- today's, before the program is in the channel: it's the same person
  const PARTS = { found: 'what a search found', queue: 'what comes next', log: 'what was done' };
  const MEMBERS = 'button:is([aria-label="Hide member list"], [aria-label="Show member list"])';
  /** Its own window comes with the last piece. */
  const LATER = '.guild-events-button, .guild-menu-item:has(.fa-trophy) { display: none !important; }';
  if (hasPictures) {
    const { page } = ann;
    await site.today(ann);
    await page.route('**/watch-party/search?*', (route) => route.fulfill({ json: { results: FOUND } }));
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
    await page.fill('.watch-party-add input', 'zoo');
    await page.keyboard.press('Enter');
    await page.waitForSelector('.watch-party-result:nth-child(3)');
    await rest(1200);
    await shoots('found');
    await page.click('button[aria-label="Close the search results"]');
    await page.fill('.watch-party-add input', '');
    await fills();
    await page.waitForSelector('.watch-party-item:nth-child(2)');
    await rest(1500);
    await shoots('queue');
    await page.click('.watch-party-activity-toggle');
    await shoots('log');
    ok("today's pictures");
  }
  await ann.page.goto(`${WEB}/friends`);
  await ends();

  // ---- the program
  const change = (path, said) => { if (path.includes('/watch-party/search')) said.results = path.includes('nothing') ? [] : FOUND; };
  const env = { ...room.env, ...site.env };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96', theme: themes[0], env, change }, async (first, { mine, start }) => {
    let app = first;
    let seen = 0;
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
        await app.place('party-empty');
        await rest(300);
        await looksFor('zoo');
        await app.place(`add ${BUNNY}`);
        await rest(1200);
        await shot('found');
        await app.click('close-search');
        await empties();
        seen = site.did.length;
        await fills();
        await app.place('queued Big Buck Bunny 60fps 4K - Official Blender Foundation Short Film');
        await until('the player', () => site.did.slice(seen).some(([what, address]) => what === 'pauseVideo' || what === 'seekTo' || (what === 'opened' && !address.includes('autoplay=1'))), 40000);
        await rest(1200);
        await shot('queue');
        await app.click('party-log');
        await app.place('party-done');
        await shot('log');
      }
      return;
    }

    await app.click('watch-together');
    await app.place('party-empty');
    await rest(300);
    await looksFor('zoo');
    await app.place(`add ${ZOO}`);
    ok('words are searched for');
    await app.click(`add ${ZOO}`);
    await until('it to be on', async () => (await party())?.current.video_id === ZOO);
    ok("pressed with nothing on: it's on");
    await app.place('party-player');
    await rest(500);
    await app.click(`add ${RICK}`);
    await until('it to come next', async () => await titles() === RICK);
    await app.click(`add ${BUNNY}`);
    await until('the other after it', async () => await titles() === `${RICK},${BUNNY}`);
    ok('and two more are after it');
    await rest(400);
    await app.picture(join(out, 'added.png'), { moves: true });
    await app.click(`add ${BUNNY}`);
    await rest(500);
    check(await titles() === `${RICK},${BUNNY}`, "what was added isn't twice");
    await empties();
    await app.type('nothing at all');
    await app.key('Return');
    await app.place('found-none');
    ok('found nothing: said');
    await app.click('close-search');
    await app.gone('party-results');
    await empties();
    await app.type('https://example.com/video');
    await app.click('party-add');
    await app.place('party-trouble');
    ok('a link to something else: refused');
    await empties();
    await app.type(`youtu.be/${ZOO}`);
    await app.key('Return');
    await until('it to be added', async () => await titles() === `${RICK},${BUNNY},${ZOO}`);
    await app.gone('party-trouble');
    await rest(300);
    await app.type('zoo');
    await app.key('Return');
    await app.place('party-results');
    ok("a link: added, and the box is empty and has the keyboard still");
    await app.click('close-search');
    await app.gone('party-results');

    // The names that the server got from YouTube.
    const names = (await party()).queue.map((item) => `queued ${item.title}`);
    await app.wheel('party-queue', 12);
    await rest(500);
    const middle = async (name) => { const [x, y, width, height] = await app.place(name); return [x + width / 2, y + height / 2, height]; };
    const [x, y] = await middle(names[2]);
    const [, up, high] = await middle(names[0]);
    await app.drag([x, y], [x, up - high / 4], 400);
    await until('the last to be the first', async () => await titles() === `${ZOO},${RICK},${BUNNY}`);
    ok('the last dragged to the front: so for everybody');
    await rest(400);
    await app.grab([x, up]);
    const [, end] = await middle(names[1]);
    await app.move([x, up + 20]);
    await app.move([x, end + 4]);
    await rest(300);
    await app.picture(join(out, 'dragged.png'), { moves: true });
    await app.drop();
    await until('it to be the last', async () => await titles() === `${RICK},${BUNNY},${ZOO}`);
    ok('and back to the end');
    await rest(400);
    await app.click(names[1]);
    await rest(400);
    check(await titles() === `${RICK},${BUNNY},${ZOO}`, 'only pressed, it stays');
    await app.click('party-remove');
    await until('one to go', async () => (await party()).queue.length === 2);
    ok('one is taken out');

    await app.wheel('party-side', 30);
    await rest(400);
    await app.click('party-log');
    await app.place('party-done');
    await app.wheel('party-side', 30);
    await rest(400);
    await app.picture(join(out, 'done.png'), { moves: true });
    ok('what was done');

    await ends();
    await lets('QUEUE_VIDEOS');
    await adds(ZOO);
    await adds(RICK);
    await asked(ann.page, 'POST', `${PARTY}/queue`, { videoId: BUNNY });
    mine.wear(themes[0], { muting: { is_muted: true }, hides_guild_members: true });
    app = await start();
    await comes();
    await app.place('party-remove');
    await rest(500);
    const now = (await party()).queue.map((item) => `queued ${item.title}`);
    const [rx, ry] = await middle(now[1]);
    const [, first1] = await middle(now[0]);
    await app.drag([rx, ry], [rx, first1 - 15], 300);
    await rest(500);
    check(await titles() === `${RICK},${BUNNY}`, "without the permission the queue can't be moved");
    await app.click('party-remove');
    await until("one's own to go", async () => await titles() === RICK);
    await app.gone('party-remove');
    ok("but one's own can be taken out, and only those");
    await lets('CONTROL_PLAYBACK');
    await bens('PUT', `guilds/${guild}/channels/${lounge}/overrides/role/${everyone}`, { allow: 0, deny: Number(PERMISSIONS.QUEUE_VIDEOS) });
    await app.gone('party-box');
    ok('without that one either, nothing can be added');
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  site?.close();
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
