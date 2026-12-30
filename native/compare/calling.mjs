// Calls with somebody in today's app, in Chrome, with the real program, a throwaway server and a pretend microphone: who rings, who's
// heard, what each sees of the other. Needs cargo build -p voicaw-app --features drive
//   node compare/calling.mjs <folder for pictures>
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { RoomServiceClient } from 'livekit-server-sdk';
import { clipboard, until } from './drive.mjs';
import { desktop, used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-calling-'));
mkdirSync(out, { recursive: true });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const { fakeMicArgs, livekitInfoPath, makeFriends, openChat, signUp } = await import('../../e2e/helpers.mjs');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-calling-room-'));
const today = await startToday(fakeMicArgs());
let room;
let desk;

/** Picks Quit in the menu of its icon in the tray. */
const quits = () => {
  const gdbus = (...what) => execFileSync('gdbus', what, { env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: desk.address } }).toString();
  const names = gdbus('call', '--session', '-d', 'org.freedesktop.DBus', '-o', '/org/freedesktop/DBus', '-m', 'org.freedesktop.DBus.ListNames');
  const [icon] = names.match(/org\.kde\.StatusNotifierItem-[\w-]+/) ?? [];
  if (!icon) throw new Error(`No icon in the tray: ${names}`);
  const menu = (what, ...rest) => gdbus('call', '--session', '-d', icon, '-o', '/MenuBar', '-m', `com.canonical.dbusmenu.${what}`, ...rest);
  const items = menu('GetLayout', '--', '0', '-1', '[]');
  const [, id] = items.match(/\((\d+), \{[^}]*Quit Voicaw/) ?? [];
  if (!id) throw new Error(`No Quit in ${items}`);
  menu('Event', id, 'clicked', '<0>', '0');
};

/** The loudest that page hears of the other one within 1.5 s. */
const level = (page) => page.evaluate(async () => {
  const element = document.querySelector('[data-voice-audio] audio');
  if (!element?.srcObject) return -1;
  const context = new AudioContext();
  const analyser = context.createAnalyser();
  analyser.fftSize = 2048;
  context.createMediaStreamSource(element.srcObject).connect(analyser);
  const samples = new Float32Array(analyser.fftSize);
  let most = 0;
  for (let i = 0; i < 40; i += 1) {
    await new Promise((done) => { setTimeout(done, 40); });
    analyser.getFloatTimeDomainData(samples);
    for (const one of samples) most = Math.max(most, Math.abs(one));
  }
  await context.close();
  return most;
});

try {
  room = await quietRoom(folder);
  desk = await desktop();
  const [ann, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben, cat);
  await ann.page.context().close();
  const { page } = ben;
  await openChat(page, cat.id);
  const LONG = { timeout: 20000 };
  const theirs = { rings: '.incoming-call', panel: '.call-panel', lasts: '.call-panel-status:has-text(":")', bar: '.voice-bar' };
  const goes = (what) => page.waitForSelector(theirs[what], { state: 'detached', ...LONG });
  const accepts = () => page.click('.incoming-call button[aria-label="Accept"]');
  const hears = async (is, what) => { await until(what, async () => (is ? await level(page) > 0.02 : await level(page) < 0.003), 15000); ok(what); };
  const livekit = JSON.parse(readFileSync(livekitInfoPath(), 'utf8'));
  const rooms = new RoomServiceClient(livekit.url, livekit.key, livekit.secret);

  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':99', env: room.env, bus: desk.address }, async (app, { mine, start }) => {
    const row = (one) => `row ${one.name}`;
    const plays = async (is, what) => {
      await until(what, async () => { const most = await room.loudest(700); return is(most); }, 12000);
      ok(what);
    };
    const calls = async () => {
      await app.place('call');
      // While another one's going it doesn't answer.
      await until('the call button', async () => { await app.click('call'); await rest(150); return app.has('call-panel'); });
    };
    const lasts = async () => { await until('the call to be there', () => app.has('call-lasts'), 20000); await page.waitForSelector(theirs.lasts, LONG); };
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.click(row(ben));
    await app.place('message-box');

    // ---- we call
    await calls();
    await app.place('call-rings');
    await page.waitForSelector(`${theirs.rings}:has-text("${ann.name}")`, LONG);
    ok('it rings there');
    await plays((it) => it > 0.01, 'and it is heard to ring here');
    await app.picture(join(out, 'calls.png'), { moves: true });
    await accepts();
    await lasts();
    ok('answered: both are in');
    const speech = room.speaks(20);
    const tracks = await until('both microphones', async () => {
      const [current] = await rooms.listRooms();
      const all = (await rooms.listParticipants(current.name)).flatMap((one) => one.tracks);
      return all.length === 2 && all;
    });
    check(tracks.every((one) => one.encryption), 'the server has two microphones, both encrypted');
    await hears(true, "we're heard there");
    await plays((it) => it > 0.05, "they're heard here");
    await page.waitForSelector('.call-panel .user-avatar.speaking', LONG);
    ok('and seen to talk there');
    await until('them to talk here', () => app.has('other-talking'));
    ok('as they are here');
    await app.picture(join(out, 'in-call.png'), { moves: true });

    // ---- muted, at either end
    await app.click('call-mute');
    await page.waitForSelector('.call-panel [aria-label="Muted"]', LONG);
    await hears(false, "muted here: seen there, and nothing's heard");
    await app.click('mute');
    await hears(true, 'and heard again');
    await page.click('.call-panel button[aria-label="Mute"]');
    await app.place('other-muted');
    ok('muted there: seen here');
    await plays((it) => it < 0.003, 'and nothing is heard');
    await page.click('.call-panel button[aria-label="Unmute"]');
    await app.gone('other-muted');
    await app.click('deafen');
    await plays((it) => it < 0.003, 'deafened: nobody is heard');
    await hears(false, 'and nobody hears us');
    await app.click('deafen');
    await plays((it) => it > 0.05, 'and all of it again');

    // ---- how loud they are
    const them = () => ['other', 'other-talking'].find((it) => app.has(it)) ?? 'other';
    await app.click(them());
    await app.place('volume-menu');
    await app.key('Home');
    await plays((it) => it < 0.003, 'as quiet as they can be: not heard');
    await app.picture(join(out, 'volume.png'), { moves: true });
    await app.click('reset-volume');
    await plays((it) => it > 0.05, 'and as loud as they come');
    await app.key('Escape');
    await app.gone('volume-menu');
    await app.click(them(), 3);
    await app.click('copy-person');
    await app.gone('volume-menu');
    await until('the id', () => { try { return clipboard(app.display) === String(ben.id); } catch { return false; } });
    ok('their id is copied');
    await app.click(them(), 3);
    await app.place('volume-menu');
    await app.click('message-box');
    await app.gone('volume-menu');
    ok('it closes with Escape, and by pressing beside it');

    // ---- it ends
    await app.click('call-hang-up');
    await app.gone('call-panel');
    await goes('panel');
    await goes('bar');
    ok('hung up here: over for both');
    await until('the microphone to be off', () => !room.listens());
    ok('the microphone is off');
    speech.kill();

    // ---- they call, while we're somewhere else
    await app.click(row(cat));
    await openChat(page, ann.id);
    const theyCall = async () => { await page.click(`button[aria-label="Call ${ann.name}"]:not([disabled])`); await app.place('ringing'); };
    await theyCall();
    await plays((it) => it > 0.01, "somebody's calling: it rings");
    await app.picture(join(out, 'ringing.png'), { moves: true });
    await app.click('decline');
    await page.waitForSelector(`.voice-bar-message:has-text("${ann.name} declined the call.")`, LONG);
    await app.gone('ringing');
    ok("declined: they're told");
    await plays((it) => it === 0, 'and nothing rings any more');
    await page.click('.voice-bar button[aria-label="Dismiss"]');
    await theyCall();
    await app.click('accept');
    await lasts();
    check(app.has('call-panel') && !app.has('ringing'), 'answered from elsewhere: the chat with them is open');
    await app.click(row(cat));
    await app.gone('call-panel');
    check(app.has('call-bar'), 'the bar stays wherever one goes');
    await app.click('call-title');
    await app.place('call-panel');
    ok('and leads back');
    await page.click('.call-panel button[aria-label="Hang up"]');
    await app.gone('call-bar');
    ok('hung up there: over here');

    // ---- from the list, and declined
    await app.click('row Friends');
    await app.gone('message-box');
    await until('its menu to call them', async () => {
      await app.click(row(ben), 3);
      await app.place('Pin Conversation');
      if (app.has('Start Call')) return true;
      await app.key('Escape');
      return false;
    });
    await app.click('Start Call');
    await app.place('call-panel');
    ok('called from the list: the chat with them is open');
    await page.click('.incoming-call button[aria-label="Decline"]', LONG);
    await app.place('call-notice');
    await app.picture(join(out, 'declined.png'));
    await app.click('dismiss-notice');
    await app.gone('call-notice');
    ok("declined there: it's said here, until it's dismissed");

    // ---- push to talk
    mine.wear('dark', { voice: { is_push_to_talk: true, push_to_talk_key: 'F8' } });
    app = await start();
    await app.click(row(ben));
    room.speaks(20);
    await calls();
    await page.waitForSelector(theirs.rings, LONG);
    await accepts();
    await lasts();
    await app.place('call-hold-to-talk');
    await rest(1000);
    await hears(false, "push to talk: nobody hears us");
    await app.down('F8');
    await hears(true, "unless the key's held");
    await app.up('F8');
    await hears(false, 'and no more once it is let go');
    const held = app.drag('hold-to-talk', 'hold-to-talk', 4000);
    await hears(true, 'the button does the same');
    await held;
    await hears(false, 'until it is let go');
    // It has the keyboard now.
    await app.down('space');
    await hears(true, 'as it does with the keyboard');
    await app.up('space');
    await hears(false, 'and stops again');

    // ---- there's no microphone any more
    room.falls();
    await until("what's wrong", () => app.has('call-trouble'), 15000);
    await page.waitForSelector('.call-panel [aria-label="Muted"]', LONG);
    await app.picture(join(out, 'trouble.png'), { moves: true });
    ok("no microphone: it's said here, and we're muted there");
    await app.click('call-hang-up');
    await goes('bar');

    // ---- leaving altogether
    await calls();
    await page.waitForSelector(theirs.rings, LONG);
    await accepts();
    await page.waitForSelector(theirs.lasts, LONG);
    await app.click('me');
    await app.click('log-out');
    await app.place('log-in');
    await goes('panel');
    ok('logging out hangs up');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.click(row(ben));
    await calls();
    await page.waitForSelector(theirs.rings, LONG);
    await accepts();
    await page.waitForSelector(theirs.lasts, LONG);
    await app.closes();
    await rest(1500);
    check(await page.isVisible(theirs.lasts), 'the call goes on without the window');
    quits();
    await goes('panel');
    ok('quitting hangs up');
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  await room?.close();
  await desk?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
