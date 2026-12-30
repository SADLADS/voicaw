// A video's controls and full screen, in the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive --bins, voicaw-decoder and env.sh
//   node compare/film.mjs <folder for pictures> [themes, or all] [--pictures: only those | --does: none]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-film-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const given = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = process.argv.includes('--does') ? [] : given[0] === 'all' ? THEMES : given.length ? given : ['dark', 'light'];
const display = process.env.DRIVE_DISPLAY ?? ':99';
const BAR = 32;
const LENGTH = 40;
const AWAY = [1050, 200];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

/** Gets brighter by 5 in each second. */
const film = join(out, 'film.mp4');
execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'lavfi', '-i', `color=black:s=320x180:r=10:d=${LENGTH},format=gray,geq=lum='20+5*N/10'`, '-f', 'lavfi', '-i', `anullsrc=r=48000:d=${LENGTH}`, '-shortest', '-vf', 'scale=640:360:out_range=tv,format=yuv420p', '-c:v', 'libx264', '-g', '10', '-c:a', 'aac', '-movflags', '+faststart', film]);

const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');
let manager;
try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const { page } = ann;
  await page.setViewportSize({ width: SIZE.width, height: SIZE.height - BAR });
  await openChat(page, ben.id);
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.click('.attach-button').then(() => page.click('text=Upload a file'))]);
  await chooser.setFiles(film);
  await send(page, 'The film');
  await page.waitForFunction(() => /^\d+$/.test(document.querySelector('.video-player')?.closest('[data-msg-id]')?.dataset.msgId ?? ''));

  /** Where the picture is, as [x, y, width, height]. */
  const inside = ([x, y, width], [across, up], high) => [x + (across < 0 ? width + across : across), y + high - up];
  const states = {
    // At 40 %, the pointer away.
    paused: async (at, move) => move(AWAY),
    along: async (at, move) => move(at([300, 46])),
    loud: async (at, move) => { await move(at([57, 20])); await rest(400); await move(at([90, 20])); },
  };

  const shown = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); localStorage.setItem('videoPrefs', '{"volume":0.6,"muted":false}'); }, theme);
    await page.goto(`${WEB}/dm/${ben.id}`);
    await page.waitForSelector('.video-player');
    await rest(800);
    await page.click('.video-big-play');
    await page.waitForFunction(() => document.querySelector('video')?.currentTime > 0.2);
    await page.click('.video-surface');
    const box = await page.locator('.video-player').boundingBox();
    const area = [box.x, box.y, box.width, box.height];
    const at = (where) => inside(area, where, box.height);
    await page.mouse.click(...at([14 + (box.width - 28) * 0.4, 46]));
    for (const [what, go] of Object.entries(states)) {
      await go(at, (to) => page.mouse.move(...to));
      await rest(500);
      await page.screenshot({ path: join(out, `${what}-${theme}-today.png`), clip: { x: Math.round(box.x) - 10, y: Math.round(box.y) - 10, width: Math.round(box.width) + 20, height: Math.round(box.height) + 20 } });
    }
  };

  await used(out, { display, theme: themes[0] ?? 'dark' }, async (first, { mine, start }) => {
    let app = first;
    await app.place('name');
    await app.click('name');
    await app.type(ann.name);
    await app.click('password');
    await app.type(ann.password);
    await app.key('Return');
    await app.place(`row ${ben.name}`);
    const inChat = async () => {
      await app.place(`row ${ben.name}`);
      await rest(700);
      await app.click(`row ${ben.name}`);
      const place = await app.place('film');
      await rest(1200);
      return app.place('film') ?? place;
    };
    const env = { ...process.env, DISPLAY: display };
    /** How far it is, in seconds, by its brightness beside its middle. */
    const time = async () => {
      const [x, y, , high] = await app.place('film');
      const [bright] = execFileSync('import', ['-window', 'root', '-crop', `1x1+${Math.round(x) + 40}+${Math.round(y + high / 2)}`, '+repage', '-depth', '8', 'gray:-'], { env });
      return (bright - 20) / 5;
    };
    const when = (what, is) => until(what, async () => is(await time()));
    const at = async (where) => { const area = await app.place('film'); return inside(area, where, area[3]); };
    const along = async (part) => { const [x, y, width, height] = await app.place('video-along'); return [x + width * part, y + height / 2]; };

    for (const theme of themes) {
      mine.wear(theme, { video_loudness: { volume: 0.6, is_muted: false } });
      app = await start();
      await Promise.all([shown(theme), (async () => {
        const area = await inChat();
        await app.click('film');
        await when('it to play', (now) => now > 0.2);
        await app.click('film');
        await app.click(inside(area, [14 + (area[2] - 28) * 0.4, 46], area[3]));
        for (const [what, go] of Object.entries(states)) {
          await go((where) => inside(area, where, area[3]), (to) => app.move(to));
          await rest(500);
          const path = join(out, `${what}-${theme}-native.png`);
          await app.picture(path);
          execFileSync('mogrify', ['-crop', `${Math.round(area[2]) + 20}x${Math.round(area[3]) + 20}+${Math.round(area[0]) - 10}+${Math.round(area[1]) - 10}`, '+repage', path]);
        }
      })()]);
      for (const what of Object.keys(states)) console.log(`  ${what} ${theme}: ${sideBySide(...['-native', '-today', ''].map((which) => join(out, `${what}-${theme}${which}.png`))).toFixed(2)} % differs`);
    }
    if (process.argv.includes('--pictures')) return;

    if (themes.length) { mine.wear('dark'); app = await start(); }
    const home = String(await inChat());
    check(!app.has('play-video'), 'there are controls before it is played');
    await app.click('film');
    await when('it to play', (now) => now > 0.2);
    await app.place('play-video');
    await app.gone('play-video');
    await app.hidden();
    ok('its controls go while it plays, and so does the pointer');
    await app.move(await at([60, 100]));
    await app.place('play-video');
    await app.hidden(false);
    await app.move(AWAY);
    await app.gone('play-video');
    ok('they are back once it is moved, and gone when it leaves');

    await app.key('k');
    await rest(300);
    const [paused] = [await time(), await rest(500)];
    check(await time() === paused && app.has('play-video'), 'k does not pause it, or its controls are gone');
    await app.click(await along(0.5));
    await when('its middle', (now) => Math.abs(now - LENGTH / 2) < 0.7);
    await app.drag(await along(0.5), await along(0.25));
    await when('its first quarter', (now) => Math.abs(now - LENGTH / 4) < 0.7);
    await app.key('End');
    await when('its end', (now) => now > LENGTH - 1.5);
    await app.key('Home');
    await when('its start', (now) => now < 0.5);
    await app.key('Right');
    await when('five seconds', (now) => Math.abs(now - 5) < 0.5);
    ok('it goes where its bar is pressed, dragged, or told by the keyboard');

    const settings = () => JSON.parse(readFileSync(join(mine.home, 'voicaw/settings.json'), 'utf8')).video_loudness;
    await app.move('mute-video');
    await rest(400);
    const [x, y, width, height] = await app.place('video-loudness');
    check(width === 64, `how loud it is is ${width} wide`);
    await app.click([x + 6 + 52 * 0.25, y + height / 2]);
    await until('it to be kept', () => Math.abs(settings().volume - 0.25) < 0.001);
    await app.key('Up');
    await until('it to be louder', () => Math.abs(settings().volume - 0.3) < 0.001);
    await app.click('mute-video');
    await until('it to be silent', () => settings().is_muted && Math.abs(settings().volume - 0.3) < 0.001);
    await app.move(AWAY);
    await app.key('m');
    await until('it to be heard', () => !settings().is_muted);
    ok('how loud it is is kept, and it is silenced by its button and by m');

    manager = spawn('python3', [fileURLToPath(new URL('manager.py', import.meta.url))], { env, stdio: ['ignore', 'pipe', 'inherit'] });
    const said = [];
    const lines = createInterface({ input: manager.stdout });
    lines.on('line', (line) => said.push(line));
    await once(lines, 'line');
    const isFull = async () => { await until('the whole screen', () => said.at(-1) === 'full'); await until('it to be as large', async () => { const [left, top, across, down] = await app.place('film'); return !left && !top && across === SIZE.width && down === SIZE.height + 200; }); };
    const isBack = async () => { await until('the window', () => said.at(-1) === 'back'); await until('it in its message', async () => String(await app.place('film')) === home); await app.place('title-bar'); };
    await app.click('full-screen');
    await isFull();
    check(!app.has('title-bar'), 'the title bar is there');
    await app.move([500, 400]);
    await app.place('play-video');
    // Black above it, which `app.picture` takes for a window that isn't drawn yet.
    await rest(300);
    execFileSync('import', ['-window', 'root', join(out, 'full.png')], { env });
    await app.key('Right');
    await when('five seconds on', (now) => Math.abs(now - 10) < 0.5);
    await app.key('k');
    await when('it to go on', (now) => now > 11);
    await app.gone('play-video');
    await app.key('Escape');
    await isBack();
    const before = await time();
    await when('it to go on there', (now) => now > before + 0.5);
    ok('it has the whole screen, and goes on in its message after Escape');
    await app.key('f');
    await isFull();
    await app.key('f');
    await isBack();
    await app.doubleClick('film');
    await isFull();
    await app.doubleClick([500, 300]);
    await isBack();
    ok('so it does with f, and by two clicks');
    await app.key('f');
    await isFull();
    await app.click([500, 400], 8);
    await isBack();
    ok('going back closes it');
  });
} finally {
  if (manager?.exitCode === null) manager.kill();
  await today.close();
  rmSync(film);
}
console.log(`Pictures in ${out}`);
