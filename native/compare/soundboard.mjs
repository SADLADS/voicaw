// A voice channel's soundboard, with the real program and two people in today's app in Chrome: the panel and whose sound it is beside
// today's, and what's heard of it, through a sound server of its own.
// Needs cargo build -p voicaw-app -p voicaw-decoder --features voicaw-app/drive --bins
//   node compare/soundboard.mjs <folder for pictures> [themes, or all] [--pictures | --acting]
// --pictures: only those. --acting: only what it does. Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others.
// Playing too often can't be tried: the throwaway server lets everybody.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { quietRoom } from './room.mjs';
import { LONG } from './sharing.mjs';
import { WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-soundboard-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const wanted = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = wanted[0] === 'all' ? THEMES : wanted.length ? wanted : ['dark', 'light'];
const HEIGHT = SIZE.height - 32;
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); ok(what); };
const { fakeMicArgs, makeFriends, signUp } = await import('../../e2e/helpers.mjs');
const { PERMISSIONS } = await import('../../client/src/utils/permissions.js');
const folder = mkdtempSync(join(tmpdir(), 'voicaw-soundboard-room-'));
/** Half as loud as they go. The app plays that at a fifth: 0.1. */
const TYPES = { wav: 'audio/wav', ogg: 'audio/ogg', mp3: 'audio/mpeg' };
const tone = (kind, seconds) => {
  const path = join(folder, `${kind}-${seconds}.${kind}`);
  execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'lavfi', '-i', `aevalsrc=0.5*sin(2*PI*440*t):s=24000:d=${seconds}`, ...(kind === 'ogg' ? ['-c:a', 'libvorbis'] : []), path]);
  return { file: readFileSync(path), type: TYPES[kind] };
};

const today = await startToday(fakeMicArgs());
let room;
try {
  room = await quietRoom(folder);
  const [ann, ben, cat] = await Promise.all(['ann', 'ben', 'cat'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben, cat);
  const bens = (method, path, body) => asked(ben.page, method, path, body);
  const makesGuild = async (name, ...who) => {
    const { id } = await bens('POST', 'guilds', { name });
    const { code } = await bens('POST', `guilds/${id}/invites`, {});
    for (const one of who) await asked(one.page, 'POST', `invites/${code}`);
    return id;
  };
  const adds = async (guild, name, emoji, { file, type }) => {
    const { sound, uploadUrl } = await bens('POST', `guilds/${guild}/soundboard`, { name, emoji, volume: 1, type, size: file.length });
    const { ok: isUp } = await fetch(uploadUrl, { method: 'PUT', headers: { 'Content-Type': type }, body: file });
    if (!isUp) throw new Error(`${name} wasn't uploaded`);
    await bens('POST', `guilds/${guild}/soundboard/${sound.id}/ready`);
    return sound.id;
  };
  const guild = await makesGuild('Club', ann, cat);
  const { channels: [general] } = await bens('GET', `guilds/${guild}`);
  const lounge = (await bens('POST', `guilds/${guild}/channels`, { name: 'lounge', type: 'voice' })).id;
  const goes = async (one) => {
    await one.page.goto(`${WEB}/guild/${guild}/${general.id}`);
    await one.page.click('.guild-channel-link:has-text("lounge")', LONG);
    await one.page.waitForSelector('.voice-view-controls .soundboard-toggle', LONG);
    if (await one.page.isVisible('.voice-view-controls button[aria-label="Mute"]')) await one.page.click('.voice-view-controls button[aria-label="Mute"]');
  };
  await goes(ben);
  ok('a guild with a voice channel');

  const plays = (one, sound) => asked(one.page, 'POST', `guilds/${guild}/channels/${lounge}/soundboard/${sound}`);
  let sounds = {};
  let tower;
  const fills = async () => {
    sounds = { ding: await adds(guild, 'ding dong', '🔔', tone('wav', 1)), long: await adds(guild, 'a long one with a long name', null, tone('ogg', 8)) };
    tower = await makesGuild('Bell Tower', ann);
    sounds.bell = await adds(tower, 'bell', '🎉', tone('mp3', 1));
  };

  // ---- today's, before the program is in the channel: it's the same person
  const hasPictures = !process.argv.includes('--acting');
  const PARTS = { empty: 'without any', two: 'with some', bar: "from the bar", deaf: 'deafened', played: 'played' };
  /** What's compared: where it is on a window of that size, and all of it at first. */
  const drawn = {};
  if (hasPictures) {
    const { page } = ann;
    await page.setViewportSize({ width: SIZE.width, height: HEIGHT });
    await page.evaluate(() => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); });
    await goes(ann);
    await page.addStyleTag({ content: '.guild-events-button, .watch-party-toggle, .guild-menu-item:has(.fa-trophy) { display: none !important; }' });
    drawn.shot = async (what, before = async () => {}) => {
      for (const theme of themes) {
        await page.evaluate(async (theme) => (await import('/src/utils/theme.js')).setThemeChoice(theme), theme);
        await before();
        await rest(what === 'played' ? 900 : 350);
        await page.screenshot({ path: join(out, `${what}-${theme}-today.png`) });
      }
    };
    await page.click('.voice-view-controls .soundboard-toggle');
    await page.waitForSelector('.soundboard-empty:not(:has-text("Loading"))');
    await page.mouse.move(600, 5);
    await drawn.shot('empty');
    await page.keyboard.press('Escape');
    await fills();
    await page.click('.voice-view-controls .soundboard-toggle');
    await page.waitForSelector('.soundboard-group:has-text("Bell Tower")');
    // The first time it's placed before it has the other guilds', and goes past the window's end.
    await page.keyboard.press('Escape');
    await page.click('.voice-view-controls .soundboard-toggle');
    await page.waitForSelector('.soundboard-group:has-text("Bell Tower")');
    await page.mouse.move(600, 5);
    await drawn.shot('two');
    await page.keyboard.press('Escape');
    await page.click('.voice-bar .soundboard-toggle');
    await page.waitForSelector('.soundboard-group:has-text("Bell Tower")');
    await page.mouse.move(600, 5);
    await drawn.shot('bar');
    await page.keyboard.press('Escape');
    await page.click('.voice-view-controls button[aria-label="Deafen"]');
    await page.click('.voice-view-controls .soundboard-toggle');
    await page.waitForSelector('.soundboard-note');
    await page.mouse.move(600, 5);
    await drawn.shot('deaf');
    await page.keyboard.press('Escape');
    await page.click('.voice-view-controls button[aria-label="Undeafen"]');
    await page.mouse.move(600, 5);
    await rest(300);
    await drawn.shot('played', async () => { await plays(ben, sounds.ding); await page.waitForSelector('.voice-tile-effect'); });
    ok("today's pictures");
  } else {
    await fills();
  }
  await ann.page.goto(`${WEB}/friends`);

  // ---- the program
  /** The guild has none; we may not play any; there's one the server doesn't know. */
  let [isEmpty, isBarred, isHaunted] = [hasPictures, false, false];
  const change = (path, said) => {
    if (path.endsWith('/soundboard') && isEmpty) said.sounds = [];
    if (path.endsWith('/join-sound') && isEmpty) said.guilds = [];
    if (path.endsWith('/soundboard') && isHaunted) said.sounds.push({ ...said.sounds[0], id: 999999, name: 'ghost' });
    if (isBarred && said?.channels) for (const one of said.channels) if (one.my_permissions != null) one.my_permissions = Number(BigInt(one.my_permissions) & ~BigInt(PERMISSIONS.USE_SOUNDBOARD));
  };
  await used(out, { display: process.env.DRIVE_DISPLAY ?? ':94', theme: themes[0], env: room.env, change }, async (first, { mine, start }) => {
    let app = first;
    const comes = async () => {
      await app.click('guild Club');
      await app.place('message-box');
      await rest(300);
      await app.click('channel lounge');
      await app.place('call-soundboard');
      await app.place(`tile here ${ann.name}`);
    };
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
        if (theme !== themes[0]) { isEmpty = true; mine.wear(theme, { muting: { is_muted: true } }); app = await start(); await comes(); }
        const shot = async (what) => {
          await app.move([600, 40]);
          await rest(what === 'played' ? 650 : 400);
          const [native, theirs] = ['native', 'today'].map((whose) => join(out, `${what}-${theme}-${whose}.png`));
          await app.picture(native, { moves: true });
          execFileSync('mogrify', ['-crop', `${SIZE.width}x${HEIGHT}+0+32`, '+repage', native]);
          console.log(`  ${PARTS[what]}, ${theme}: ${sideBySide(native, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
        };
        const opens = async (button, has) => { await app.click(button); await app.place('soundboard-panel'); if (has) await app.place(has); };
        const closes = async () => { await app.key('Escape'); await app.gone('soundboard-panel'); };
        await opens('call-soundboard');
        await shot('empty');
        await closes();
        isEmpty = false;
        await opens('call-soundboard', 'play bell');
        await shot('two');
        await closes();
        await opens('soundboard', 'play bell');
        await shot('bar');
        await closes();
        await app.click('call-deafen');
        await opens('call-soundboard', 'soundboard-note');
        await shot('deaf');
        await closes();
        await app.click('call-deafen');
        await app.move([600, 40]);
        await plays(ben, sounds.ding);
        await app.place(`sound of ${ben.name}`);
        await shot('played');
      }
      return;
    }

    // ---- heard
    const near = (level, wanted) => Math.abs(level - wanted) < wanted / 4;
    const quiet = (what) => until(what, async () => await room.loudest(300) < 0.003, 12000);
    const heard = async (what, wanted = 0.1) => { const levels = []; try { await until(what, async () => { levels.push(await room.loudest(300)); return near(levels.at(-1), wanted); }, 4000); } catch (error) { throw new Error(`${error.message}, but ${levels.map((it) => it.toFixed(3))}`); } };
    const seen = (one) => ben.page.waitForSelector(`.voice-tile:has-text("${one.name}") .voice-tile-effect`, { timeout: 5000 });
    const unseen = (one) => ben.page.waitForSelector(`.voice-tile:has-text("${one.name}") .voice-tile-effect`, { state: 'detached', timeout: 5000 });
    const opens = async (button = 'call-soundboard') => { await app.click(button); await app.place('play bell'); await rest(300); };
    await quiet('nothing to be heard at first');
    await opens();
    let from = Date.now();
    await app.click('play a long one with a long name');
    await Promise.all([seen(ann), app.place(`sound of ${ann.name}`), heard('an Ogg file of ours')]);
    ok('played: heard here, a fifth as loud, and everybody sees whose it is');
    check(app.has('soundboard-panel'), 'and the panel stays');
    await quiet('it to end');
    const lasted = (Date.now() - from) / 1000;
    check(lasted > 4.8 && lasted < 7, `one of 8 s is cut (${lasted.toFixed(1)} s with what it takes to hear that)`);
    await app.gone(`sound of ${ann.name}`);
    await unseen(ann);
    await app.click('play bell');
    await Promise.all([seen(ann), heard("an MP3 of another guild's")]);
    ok("another guild's plays here too");
    await quiet('it to end');
    await unseen(ann);

    // ---- only here
    await app.click('preview ding dong');
    await heard('it tried');
    check(!app.has(`sound of ${ann.name}`) && !(await ben.page.isVisible('.voice-tile-effect')), 'tried: heard here, and nobody else knows');
    await quiet('it to end');

    // ---- one after the other
    await plays(ben, sounds.long);
    await heard("ben's long one");
    await plays(ben, sounds.ding);
    from = Date.now();
    await rest(300);
    check(near(await room.loudest(300), 0.1), "another of theirs ends the one before, so it's no louder");
    await quiet('both to be over');
    check(Date.now() - from < 3500, 'and nothing is left of that');
    await plays(ben, sounds.long);
    await heard("ben's long one again");
    await app.click('play ding dong');
    await rest(1700);
    check(near(await room.loudest(300), 0.1), "ours doesn't end theirs");
    await quiet('it to end');

    // ---- closing it
    await app.key('Escape');
    await app.gone('soundboard-panel');
    await opens();
    await app.click('call-soundboard');
    await app.gone('soundboard-panel');
    ok('Escape closes it, and so does its button');
    await opens();
    await app.resize({ width: SIZE.width - 40, height: SIZE.height });
    await app.gone('soundboard-panel');
    await app.resize(SIZE);
    await rest(300);
    ok('and another size of the window');
    await opens('soundboard');
    await app.click('call-deafen');
    await app.gone('soundboard-panel');
    await app.click('call-soundboard');
    await app.place('soundboard-note');
    await app.click('play ding dong');
    await rest(500);
    check(!app.has(`sound of ${ann.name}`), 'a press elsewhere closes it; deafened: nothing can be played');
    await plays(ben, sounds.ding);
    await app.place(`sound of ${ben.name}`);
    check(await room.loudest(700) < 0.003, "nor heard, though it's seen");
    await app.key('Escape');
    await app.click('call-deafen');
    await opens();
    await app.click('soundboard-settings');
    await app.gone('voice-page');
    check(!app.has('soundboard-panel'), 'and there is a way to its settings');

    // ---- chosen in the settings, and the ones people come with
    await asked(cat.page, 'PUT', 'soundboard/join-sound', { soundId: sounds.ding });
    isHaunted = true;
    // Without the app's own for whoever comes, which would be heard too.
    mine.wear(themes[0], { muting: { is_muted: true }, sounds: { off: ['userJoin'] }, voice: { plays_sounds: false, join_sounds_volume: 0.4 } });
    app = await start();
    await comes();
    await rest(700);
    await plays(ben, sounds.ding);
    await app.place(`sound of ${ben.name}`);
    const level = await room.loudest(700);
    check(level < 0.003, `not to be heard: it isn't (${level.toFixed(3)}), and it's seen`);
    await Promise.all([goes(cat), app.place(`sound of ${cat.name}`).then(() => heard('what cat comes with', 0.2))]);
    ok('somebody comes with theirs, twice as loud as usual as chosen');
    await opens();
    await app.click('play ghost');
    await app.place('trouble');
    await app.picture(join(out, 'trouble.png'), { moves: true });
    ok("one that isn't there any more: said");
    await bens('DELETE', `guilds/${guild}/soundboard/${sounds.long}`);
    await app.gone('play a long one with a long name');
    ok('one that is deleted goes from the panel');
    isBarred = true;
    app = await start();
    await comes();
    await opens();
    await app.place('soundboard-note');
    await app.click('play ding dong');
    await rest(500);
    check(!app.has(`sound of ${ann.name}`), 'without the permission nothing can be played');
    await app.click('voice-leave');
    await app.gone('soundboard-panel');
    ok('left: gone with it');
  });
  console.log(`Look at the pictures: ${out}`);
} finally {
  await room?.close();
  await today.close();
  rmSync(folder, { recursive: true, force: true });
}
