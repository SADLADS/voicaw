// A video that goes on in a corner, or in a window of its own, in the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive --bins, voicaw-decoder and env.sh
//   node compare/corner.mjs <folder for pictures> [themes, or all] [--pictures: only those | --does: none]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { desktop, used } from './computer.mjs';
import { WEB, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-corner-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const given = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = process.argv.includes('--does') ? [] : given[0] === 'all' ? THEMES : given.length ? given : ['dark', 'light'];
const display = process.env.DRIVE_DISPLAY ?? ':99';
const BAR = 32;
const LENGTH = 50;
const UP = -30;
const AWAY = [600, 250];
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

/** Gets brighter by 4 in each second. */
const film = join(out, 'film.mp4');
execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'lavfi', '-i', `color=black:s=320x180:r=10:d=${LENGTH},format=gray,geq=lum='20+4*N/10'`, '-f', 'lavfi', '-i', `anullsrc=r=48000:d=${LENGTH}`, '-shortest', '-vf', 'scale=640:360:out_range=tv,format=yuv420p', '-c:v', 'libx264', '-g', '10', '-c:a', 'aac', '-movflags', '+faststart', film]);

const portal = await desktop();
const today = await startToday();
const { makeFriends, openChat, send, signUp } = await import('../../e2e/helpers.mjs');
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
  const messageId = await page.evaluate(() => document.querySelector('.video-player').closest('[data-msg-id]').dataset.msgId);

  const cut = async (what, theme, which, [x, y, width, height], from) => {
    const path = join(out, `${what}-${theme}-${which}.png`);
    await from(path);
    execFileSync('mogrify', ['-crop', `${Math.round(width) + 24}x${Math.round(height) + 24}+${Math.round(x) - 12}+${Math.round(y) - 12}`, '+repage', path]);
  };
  const box = async (what) => { const { x, y, width, height } = await page.locator(what).boundingBox(); return [x, y, width, height]; };
  /** Where 40 % of its bar is. */
  const part = ([x, y, width, height]) => [x + 14 + (width - 28) * 0.4, y + height - 46];

  const shown = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); localStorage.setItem('videoPrefs', '{"volume":0.6,"muted":false}'); }, theme);
    await page.goto(`${WEB}/dm/${ben.id}`);
    await page.waitForSelector('.video-player');
    await rest(800);
    await page.click('.video-big-play');
    await page.waitForFunction(() => document.querySelector('video')?.currentTime > 0.2);
    await page.click('a[href="/dm/notes"]');
    await page.waitForSelector('.floating-video.corner');
    // A click on its picture doesn't stop it there (NATIVE.md, Questions).
    await page.hover('.floating-video .video-surface');
    await page.click('.floating-video [aria-label="Pause"]');
    await rest(400);
    await page.mouse.click(...part(await box('.floating-video .video-player')));
    await page.mouse.move(AWAY[0], AWAY[1] - BAR);
    await rest(500);
    await cut('corner', theme, 'today', await box('.floating-video.corner'), (path) => page.screenshot({ path }));
    await page.click('.floating-video [aria-label="Go to message"]');
    await page.waitForSelector('.floating-video', { state: 'detached' });
    await rest(400);
    const [popup] = await Promise.all([page.waitForEvent('popup'), page.click('.video-player [aria-label="Pop out"]')]);
    await page.waitForSelector('.video-away');
    await page.mouse.move(AWAY[0], AWAY[1] - BAR);
    // The message somebody was brought to is lit for a while.
    await rest(2500);
    await cut('away', theme, 'today', await box('.video-player'), (path) => page.screenshot({ path }));
    await popup.close();
  };

  await used(out, { display, theme: themes[0] ?? 'dark', bus: portal.address }, async (first, { mine, start }) => {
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
      await app.place('film');
      await rest(1200);
    };
    const env = { ...process.env, DISPLAY: display };
    /** How far it is, in seconds, by how bright it is in its upper left quarter. */
    const time = async (what = 'film') => {
      const [x, y, width, height] = await app.place(what);
      const [bright] = execFileSync('import', ['-window', 'root', '-crop', `1x1+${Math.round(x + width / 4)}+${Math.round(y + height / 4)}`, '+repage', '-depth', '8', 'gray:-'], { env });
      return (bright - 20) / 4;
    };
    const plays = async (what) => { const from = await time(what); await until(`"${what ?? 'film'}" to go on`, async () => await time(what) > from + 0.4); return from; };
    const settings = () => JSON.parse(readFileSync(join(mine.home, 'voicaw/settings.json'), 'utf8')).pip;

    for (const theme of themes) {
      mine.wear(theme, { video_loudness: { volume: 0.6, is_muted: false } });
      app = await start();
      await Promise.all([shown(theme), (async () => {
        await inChat();
        await app.click('film');
        await plays();
        await app.click('row Notes');
        const corner = await app.place('corner');
        await rest(300);
        await app.click([corner[0] + 160, corner[1] + 96]);
        await rest(400);
        await app.click(part(await app.place('film')));
        await app.move(AWAY);
        await rest(500);
        await cut('corner', theme, 'native', corner, (path) => app.picture(path));
        await app.click('to-message');
        await app.gone('corner');
        await rest(300);
        await app.click('pop-out');
        const away = await app.place('away');
        await app.place('other film');
        // It's over the app here, where nothing manages windows.
        await app.front();
        await app.move(AWAY);
        await rest(2500);
        await cut('away', theme, 'native', away, (path) => app.picture(path));
      })()]);
      for (const what of ['corner', 'away']) console.log(`  ${what} ${theme}: ${sideBySide(...['-native', '-today', ''].map((which) => join(out, `${what}-${theme}${which}.png`))).toFixed(2)} % differs`);
    }
    if (process.argv.includes('--pictures')) return;

    // Another one among their notes, and enough under the first to scroll it away.
    await page.goto(`${WEB}/dm/notes`);
    const [notes] = await Promise.all([page.waitForEvent('filechooser'), page.click('.attach-button').then(() => page.click('text=Upload a file'))]);
    await notes.setFiles(film);
    await send(page, 'The other film');
    await page.waitForFunction(() => /^\d+$/.test(document.querySelector('.video-player')?.closest('[data-msg-id]')?.dataset.msgId ?? ''));
    await openChat(page, ben.id);
    for (let line = 0; line < 12; line += 1) await send(page, `Line ${line}\nand on\nand on`);

    mine.wear('dark', { pip: { on_leave: true, on_scroll: true, corner: 'bottom-right' } });
    app = await start();
    await app.place('row Notes');
    await rest(700);
    await app.click('row Notes');
    const other = await app.place('film');
    await app.click(`row ${ben.name}`);
    await app.gone('film');
    await rest(1200);
    const toFilm = async () => { await app.wheel([700, 400], UP); await app.place('film'); await rest(500); };
    await toFilm();
    await app.click('film');
    const first1 = await plays();
    await app.wheel([700, 400], -UP);
    const right = await app.place('corner');
    check(await plays() > first1, 'it began again in the corner');
    await app.wheel([700, 400], UP);
    await app.gone('corner');
    await plays();
    ok('it goes into the corner when it is scrolled away, and back, and plays on');

    await app.click('row Notes');
    await app.place('corner');
    const picture = [right[0] + 160, right[1] + 96];
    await app.click(picture);
    await rest(300);
    const stopped = await time();
    await rest(500);
    check(await time() === stopped, 'a click does not stop it');
    await app.click(picture);
    await plays();
    await app.drag(picture, [300, 150], 100);
    await until('it to be in the other corner', async () => { const [x, y] = await app.place('corner'); return x === 16 && y === 32 + 50 + 16; });
    check(settings().corner === 'top-left', `the corner that is kept is ${settings().corner}`);
    await plays();
    ok('it is stopped by a click, and dragged into another corner without one');

    // The click gives it the keyboard.
    const [x, y] = await app.place('corner');
    await app.click([x + 160, y + 96]);
    await rest(700);
    const before = await time();
    await app.key('Right');
    await until('it to be 5 s further', async () => Math.abs(await time() - before - 5) < 0.6);
    await app.key('k');
    await plays();
    await app.key('f');
    await until('it to have the whole window', async () => (await app.place('film'))[2] === SIZE.width);
    await plays();
    await app.key('Escape');
    await until('it to be small again', async () => (await app.place('film'))[2] < SIZE.width / 2);
    check(app.has('corner'), 'it is in the corner again');
    await plays();
    ok('there it listens to the keyboard, and has the whole screen and goes back');

    const asked = portal.said.length;
    await app.click('save-video');
    await until('where to', () => portal.said.length > asked);
    const saved = join(out, 'saved.mp4');
    rmSync(saved, { force: true });
    portal.answer(saved);
    await until('it to be saved', () => existsSync(saved) && readFileSync(saved).equals(readFileSync(film)));
    ok('and is saved from there');

    await app.click('corner-out');
    await app.gone('corner');
    const beside = async (what) => { await app.front('film.mp4 – Voicaw'); await what(); await app.front(); };
    await app.place('other film');
    await beside(async () => {
      await rest(300);
      await plays('other film');
      execFileSync('import', ['-window', 'root', join(out, 'window.png')], { env });
      await app.click('other film');
      await rest(300);
      const still = await time('other film');
      await rest(500);
      check(await time('other film') === still, 'a click does not stop it in its window');
      await app.key('k');
      await plays('other film');
      await app.closes('film.mp4 – Voicaw');
    });
    await app.place('corner');
    await plays();
    ok('it plays in a window of its own, and closing that brings it back into the corner');

    await app.click('to-message');
    await app.gone('corner');
    await rest(500);
    await plays();
    await app.move('film');
    await app.click('pop-out');
    await app.place('away');
    await app.place('other film');
    await app.front();
    await app.click('bring-back');
    await app.gone('away');
    await until('its window to close', () => { try { execFileSync('xwininfo', ['-name', 'film.mp4 – Voicaw'], { env, stdio: 'ignore' }); return false; } catch { return true; } });
    await plays();
    ok('it is brought to its message, and back from its window');

    await app.click('row Notes');
    await app.place('corner');
    await app.click(other.slice(0, 2).map((at, n) => at + other[n + 2] / 2));
    await app.gone('corner');
    await plays();
    ok('another one that is started ends it');

    await app.click(`row ${ben.name}`);
    await app.place('corner');
    await app.click('corner-close');
    await app.gone('corner');
    await toFilm();
    await app.click('film');
    await plays();
    await app.click('film');
    await rest(700);
    await app.click('row Notes');
    await rest(700);
    check(!app.has('corner'), 'one that is paused does not come along');
    ok('one that is paused is only left');
    await app.click(`row ${ben.name}`);
    await rest(1200);
    await toFilm();
    await app.click('film');
    await plays();
    await app.click('row Notes');
    await app.place('corner');
    await page.evaluate(async (id) => { const answer = await fetch(`/api/messages/${id}`, { method: 'DELETE', headers: { 'X-Voicaw-Session': JSON.parse(localStorage.getItem('login')).sid } }); if (!answer.ok) throw new Error(answer.status); }, messageId);
    await app.gone('corner');
    ok('it ends when it is closed, and with its message');

    mine.wear('dark', { pip: { on_leave: false, on_scroll: true, corner: 'top-left' } });
    app = await start();
    await app.place('row Notes');
    await rest(700);
    await app.click('row Notes');
    await app.click('film');
    await plays();
    await app.click(`row ${ben.name}`);
    await app.gone('film');
    await rest(500);
    check(!app.has('corner'), 'it goes on though they do not want that');
    ok('it stops when it is left, if they want that');
  });
} finally {
  await today.close();
  await portal.close();
  rmSync(film);
}
console.log(`Pictures in ${out}`);
