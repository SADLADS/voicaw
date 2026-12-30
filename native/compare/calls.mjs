// How a call with somebody looks, beside today's app: the panel over the chat and the bar under the list while it rings and while
// it's going, how loud they are, and somebody calling. Needs cargo build -p voicaw-app --features drive
//   node compare/calls.mjs <folder for pictures> [themes, or all]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-calls-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const themes = process.argv[3] === 'all' ? THEMES : process.argv.slice(3).length ? process.argv.slice(3) : ['dark', 'light'];
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs, makeFriends, openChat, signUp } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-calls-room-'));
const HEIGHT = SIZE.height - 32;
/** In the window under its title bar. */
const PARTS = {
  rings: { x: 0, y: 0, width: SIZE.width, height: HEIGHT },
  going: { x: 0, y: 0, width: SIZE.width, height: HEIGHT },
  muted: { x: 0, y: 0, width: SIZE.width, height: HEIGHT },
  volume: { x: 340, y: 0, width: SIZE.width - 340, height: 420 },
  ringing: { x: 340, y: 0, width: 440, height: 90 },
  declined: { x: 0, y: HEIGHT - 160, width: 340, height: 160 },
};
const today = await startToday(fakeMicArgs());
let room;
try {
  room = await quietRoom(folder);
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  await openChat(ben.page, ann.id);
  const LONG = { timeout: 20000 };
  const accepts = () => ben.page.click('.incoming-call button[aria-label="Accept"]', LONG);
  const declines = () => ben.page.click('.incoming-call button[aria-label="Decline"]', LONG);
  const calls = () => ben.page.click(`button[aria-label="Call ${ann.name}"]:not([disabled])`, LONG);
  const over = () => ben.page.waitForSelector('.voice-bar', { state: 'detached', ...LONG });
  const hangsUp = async () => { await ben.page.click('.call-panel button[aria-label="Hang up"]', LONG); await over(); };
  const talks = '.call-panel-person:nth-child(2) .speaking';

  // ---- today's
  const { page } = ann;
  await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
  await page.evaluate(() => {
    localStorage.setItem('seasonalThemesOff', '1');
    localStorage.setItem('notificationPromptDismissed', 'can-enable');
    localStorage.setItem('audioSettings', JSON.stringify({ inputMode: 'pushToTalk', pushToTalkKey: 'F8' }));
  });
  const opened = async () => {
    await page.goto(`${WEB}/dm/${ben.id}`);
    // What isn't there yet: cameras and screens.
    await page.addStyleTag({ content: '.voice-bar-actions, .voice-view-button:is([aria-label*="amera"], [aria-label*="creen"]) { display: none !important; }' });
    await page.waitForSelector(`button[aria-label="Call ${ben.name}"]`);
  };
  await opened();
  /** In every theme: changing it doesn't end the call. */
  const drawn = async (what) => {
    for (const theme of themes) {
      await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
      await rest(350);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: PARTS[what] });
    }
  };
  const away = () => page.mouse.move(700, 600);
  await page.click(`button[aria-label="Call ${ben.name}"]`);
  await page.waitForSelector('.call-panel:has-text("Calling")', LONG);
  await away();
  await drawn('rings');
  await accepts();
  await page.waitForSelector(talks, LONG);
  await drawn('going');
  // Its right button: the left one's for who they are.
  const them = await page.locator('.call-panel-person:nth-child(2)').boundingBox();
  const at = [Math.round(them.x + 36), Math.round(them.y + 50)];
  await page.mouse.click(...at, { button: 'right' });
  await page.waitForSelector('.user-volume-menu');
  await away();
  await drawn('volume');
  await page.keyboard.press('Escape');
  await page.click('.call-panel button[aria-label="Deafen"]');
  await ben.page.click('.call-panel button[aria-label="Mute"]');
  await page.waitForSelector('.call-panel-person:nth-child(2) .call-panel-muted', LONG);
  await away();
  await drawn('muted');
  await page.click('.call-panel button[aria-label="Undeafen"]');
  await ben.page.click('.call-panel button[aria-label="Unmute"]');
  await hangsUp();
  await calls();
  await page.waitForSelector('.incoming-call', LONG);
  await away();
  await drawn('ringing');
  await page.click('.incoming-call button[aria-label="Decline"]');
  await ben.page.click('.voice-bar button[aria-label="Dismiss"]', LONG);
  await page.click(`button[aria-label="Call ${ben.name}"]:not([disabled])`);
  await declines();
  await page.waitForSelector('.voice-bar-message', LONG);
  await away();
  await drawn('declined');
  await page.context().close();

  // ---- this one's
  const voice = { is_push_to_talk: true, push_to_talk_key: 'F8' };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':98', theme: themes[0], env: room.env }, async (app, { mine, start }) => {
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.place(`row ${ben.name}`);
    for (const theme of themes) {
      mine.wear(theme, { voice });
      app = await start();
      const shot = async (what) => {
        await app.move([700, 632]);
        await rest(300);
        await app.picture(join(out, `${what}-${theme}-native.png`), { moves: true });
      };
      await app.click(`row ${ben.name}`);
      await app.place('call');
      await until('it to ring', async () => { await app.click('call'); await rest(150); return app.has('call-panel'); });
      await shot('rings');
      await accepts();
      await until('them to talk', () => app.has('other-talking'), 20000);
      await shot('going');
      await app.click([at[0], at[1] + 32], 3);
      await app.place('volume-menu');
      await shot('volume');
      await app.key('Escape');
      await app.click('call-deafen');
      await ben.page.click('.call-panel button[aria-label="Mute"]');
      await app.place('other-muted');
      await shot('muted');
      await app.click('call-deafen');
      await ben.page.click('.call-panel button[aria-label="Unmute"]');
      await hangsUp();
      await app.gone('call-bar');
      await calls();
      await app.place('ringing');
      await shot('ringing');
      await app.click('decline');
      await ben.page.click('.voice-bar button[aria-label="Dismiss"]', LONG);
      await until('it to ring', async () => { await app.click('call'); await rest(150); return app.has('call-panel'); });
      await declines();
      await app.place('call-notice');
      await shot('declined');
      await over();
    }
  });
  for (const theme of themes) {
    for (const [what, part] of Object.entries(PARTS)) {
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
