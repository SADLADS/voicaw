// A group's call, with the real program and two people in today's app in Chrome: how it looks beside today's from outside and inside,
// and who's rung, let in and heard. Needs cargo build -p voicaw-app --features drive
//   node compare/groupCalls.mjs <folder for pictures> [themes, or all]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { level, quietRoom } from './room.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-group-calls-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs, makeFriends, signUp } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-group-calls-room-'));
const HEIGHT = SIZE.height - 32;
/** In the window under its title bar. */
const PARTS = {
  outside: { x: 72, y: 0, width: SIZE.width - 72, height: 420 },
  inside: { x: 0, y: 0, width: SIZE.width, height: HEIGHT },
  ringing: { x: 340, y: 0, width: 440, height: 90 },
};
const LONG = { timeout: 20000 };
const today = await startToday(fakeMicArgs());
let room;
try {
  room = await quietRoom(folder);
  const [ann, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben, cat);
  await makeFriends(ben, cat);
  await ben.page.goto(`${WEB}/dm/friends`);
  await ben.page.click('button[aria-label="New group"]');
  await ben.page.fill('input[aria-label="Group name"]', 'Climbers');
  for (const other of [ann, cat]) await ben.page.check(`.user-picker-row:has-text("${other.name}") input`);
  await ben.page.click('button:has-text("Create Group")');
  await ben.page.waitForURL('**/dm/g/**');
  const url = ben.page.url();
  const START = 'button[aria-label="Start a group call"]:not([disabled])';
  const IN = '.group-call-panel .voice-view-controls';
  await cat.page.goto(url);
  const starts = async (one) => { await one.page.click(START, LONG); await one.page.waitForSelector(IN, LONG); };
  const joins = async (one) => { await one.page.click('.group-call-panel button:has-text("Join call")', LONG); await one.page.waitForSelector(IN, LONG); };
  const leaves = (one) => one.page.click('.group-call-panel button[aria-label="Leave call"]', LONG);
  const declines = (one) => one.page.click('.incoming-call button[aria-label="Decline"]', LONG);
  const people = (one, count) => one.page.waitForFunction((count) => document.querySelectorAll('.group-call-panel .call-panel-person').length === count, count, LONG);

  // ---- today's
  const { page } = ann;
  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
  await page.goto(url);
  // Cameras and screens aren't there yet, nor what guilds have on the rail.
  await page.addStyleTag({ content: '.voice-bar-actions, .voice-view-button:is([aria-label*="amera"], [aria-label*="creen"]), .rail-separator, .nav-item:has(.rail-add) { display: none !important; }' });
  await page.waitForSelector(START, LONG);
  /** In every theme: changing it doesn't end the call. */
  const drawn = async (what) => {
    await page.mouse.move(600, 600);
    for (const theme of themes) {
      await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
      await rest(350);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PARTS[what] });
    }
  };
  await starts(ben);
  await page.waitForSelector('.incoming-call', LONG);
  await drawn('ringing');
  await declines(ann);
  await declines(cat);
  await joins(cat);
  await people(ann, 2);
  await drawn('outside');
  await joins(ann);
  await cat.page.click('.group-call-panel button[aria-label="Mute"]');
  await page.waitForSelector('.group-call-panel [aria-label="Muted"]', LONG);
  await page.waitForSelector('.group-call-panel .user-avatar.speaking', LONG);
  await drawn('inside');
  await page.context().close();
  await people(ben, 2);

  // ---- this one's, into the call that goes on
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':96', theme: themes[0], env: room.env }, async (app, { mine, start }) => {
    const shot = async (what, theme) => {
      await app.move([600, 632]);
      await rest(300);
      await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
    };
    const is = (what, name, ms = 20000) => until(what, () => app.has(name), ms);
    const plays = async (check, what) => { await until(what, async () => check(await room.loudest(700)), 12000); ok(what); };
    const hears = async (one, is, what) => { await until(what, async () => (is ? await level(one.page) > 0.02 : await level(one.page) < 0.003), 15000); ok(what); };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.place('row Climbers');
    for (const theme of themes) {
      if (theme !== themes[0]) { mine.wear(theme); app = await start(); }
      await app.click('row Climbers');
      // Nothing was heard of it: it's the group that tells.
      await app.place('join-call');
      await shot('outside', theme);
      await app.click('join-call');
      await is('to be in it', 'call-lasts');
      await is('cat to be muted', `other-muted ${cat.name}`);
      await is('ben to talk', `other-talking ${ben.name}`);
      await shot('inside', theme);
      if (theme !== themes.at(-1)) { await app.click('call-hang-up'); await app.place('join-call'); }
    }
    ok('a call that began before the app did is joined');
    await people(ben, 3);
    ok('they see us in it');

    const speech = room.speaks(20);
    await plays((it) => it > 0.05, "they're heard here");
    // Cat is muted: ben's Chrome may play either of the two.
    await until("we're seen to talk there", () => ben.page.evaluate((id) => [...document.querySelectorAll('.group-call-panel .call-panel-person')].some((one) => one.dataset.volumeUser === String(id) && one.querySelector('.speaking')), ann.id), 15000);
    ok("we're seen to talk there");
    const ofBen = () => [`other-talking ${ben.name}`, `other ${ben.name}`].find((it) => app.has(it)) ?? `other ${ben.name}`;
    await app.click(ofBen());
    await app.place('volume-menu');
    await app.key('Home');
    await plays((it) => it < 0.003, 'ben is not heard any more');
    await cat.page.click('.group-call-panel button[aria-label="Unmute"]');
    await app.place('volume-menu');
    await plays((it) => it > 0.05, 'cat is');
    await app.click('reset-volume');
    await app.key('Escape');
    await app.gone('volume-menu');

    await app.click('call-title');
    await app.click('call-hang-up');
    await app.place('call-goes-on');
    check(!app.has('call-bar'), 'left: it goes on without us');
    await people(ben, 2);
    await app.click('row Friends');
    await app.gone('call-panel');
    await app.click('row Climbers', 3);
    await app.click('Join Call');
    await is('to be in it', 'call-lasts');
    ok('joined from the list: the group is open');
    await leaves(cat);
    await until('cat to go', () => ![`other ${cat.name}`, `other-talking ${cat.name}`, `other-muted ${cat.name}`].some((it) => app.has(it)));
    ok('cat leaves, and is gone here');
    await app.click('call-hang-up');
    await leaves(ben);
    await app.gone('call-panel');
    ok('nobody is in it any more: over');

    // ---- we start one
    await app.click('call');
    await is('to be in it', 'call-lasts');
    await cat.page.waitForSelector(`.incoming-call:has-text("${ann.name}")`, LONG);
    await ben.page.click('.incoming-call button[aria-label="Accept"]', LONG);
    await declines(cat);
    await is('ben to talk', `other-talking ${ben.name}`);
    await hears(ben, true, "started here: ben answers, and we're heard");
    speech.kill();
    await app.click('call-hang-up');
    await app.place('join-call');
    await leaves(ben);
    await app.gone('call-panel');

    // ---- it rings here
    await app.click('row Friends');
    await starts(ben);
    await app.place('ringing');
    await shot('ringing', themes.at(-1));
    await app.click('decline');
    await app.gone('ringing');
    check(await ben.page.isVisible(IN), 'declined: it goes on there');
    await leaves(ben);
    await starts(ben);
    await app.click('accept');
    await is('to be in it', 'call-lasts');
    ok('answered: the group is open');
    // Whoever leaves the group still has the call's key.
    await cat.page.click('button:has-text("Leave group")');
    await cat.page.click('.vc-dialog button:has-text("Leave Group")');
    await app.place('call-notice');
    await until('the call to be left', () => !app.has('call-hang-up'));
    await rest(300);
    await app.picture(join(out, 'left.png'));
    ok("somebody leaves the group: the call isn't private any more, and is left");
  });
  for (const theme of themes) {
    for (const [what, part] of Object.entries(PARTS)) {
      if (what === 'ringing' && theme !== themes.at(-1)) continue;
      const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
      execFileSync('mogrify', ['-crop', `${part.width}x${part.height}+${part.x}+${part.y + 32}`, '+repage', native]);
      console.log(`  ${what} ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
    }
  }
  console.log(`Look at the pictures: ${out}`);
} finally {
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
