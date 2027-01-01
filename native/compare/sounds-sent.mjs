// Sounds sent as files, and files on lines of their own, in the real program against today's server, beside today's app.
// Needs cargo build -p voicaw-app --features drive --bins, voicaw-decoder and env.sh
//   node compare/sounds-sent.mjs <folder for pictures> [themes, or all] [--pictures: only those | --does: none]
// Two at once: DRIVE_DISPLAY, E2E_WEB_PORT and the like have to be others (e2e/README.md).
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { SIZE, sideBySide, until } from './drive.mjs';
import { used } from './computer.mjs';
import { API, WEB, asked, startToday } from './today.mjs';

const out = process.argv[2] ?? mkdtempSync(join(tmpdir(), 'voicaw-sounds-sent-'));
mkdirSync(out, { recursive: true });
const THEMES = ['dark', 'light', 'familiar', 'halloween', 'christmas', 'slack'];
const given = process.argv.slice(3).filter((one) => !one.startsWith('--'));
const themes = process.argv.includes('--does') ? [] : given[0] === 'all' ? THEMES : given.length ? given : ['dark', 'light'];
const display = process.env.DRIVE_DISPLAY ?? ':99';
const BAR = 32;
const ok = (what) => console.log(`  ok   ${what}`);
const check = (is, what) => { if (!is) throw new Error(`Not so: ${what}`); };
const rest = (ms) => new Promise((done) => { setTimeout(done, ms); });

const LONG = 'a recording with a name that is far too long for the box it is in.mp3';
const sound = (name, ...codec) => {
  const path = join(out, name);
  execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'lavfi', '-i', 'sine=frequency=330:duration=20:sample_rate=48000', '-c:a', ...codec, path]);
  return { name, mimeType: '', buffer: readFileSync(path) };
};
const wav = { ...sound('tone.wav', 'pcm_s16le'), mimeType: 'audio/x-wav' };
const mp3 = { ...sound(LONG, 'libmp3lame'), mimeType: 'audio/mpeg' };
const zip = { name: 'stuff.zip', mimeType: 'application/zip', buffer: Buffer.alloc(900) };
const wma = { name: 'old.wma', mimeType: 'audio/x-ms-wma', buffer: Buffer.from('not really') };
const broken = { name: 'broken.wav', mimeType: 'audio/wav', buffer: Buffer.alloc(5000, 7) };
/** What a webhook posts, plainly: the other kinds. */
const posted = [sound('a.ogg', 'libvorbis'), sound('b.opus', 'libopus'), sound('c.m4a', 'aac'), sound('d.aac', 'aac'), sound('e.flac', 'flac')];

const today = await startToday();
const { makeFriends, openChat, signUp } = await import('../../e2e/helpers.mjs');
try {
  const [ann, ben] = await Promise.all(['ann', 'ben'].map((name) => signUp(today.browser, name)));
  await makeFriends(ann, ben);
  const { page } = ann;
  await page.setViewportSize({ width: SIZE.width, height: SIZE.height - BAR });
  await openChat(page, ben.id);
  const sends = async (files, before = '', after = '') => {
    await page.click('#dm-input');
    if (before) await page.keyboard.type(before);
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.click('.attach-button').then(() => page.click('text=Upload a file'))]);
    await chooser.setFiles(files);
    await rest(700);
    if (after) await page.keyboard.type(after);
    await page.keyboard.press('Enter');
    const name = files.at(-1).name;
    await page.waitForFunction((name) => [...document.querySelectorAll('[data-msg-id]')].some((it) => /^\d+$/.test(it.dataset.msgId) && it.textContent.includes(name)), name);
  };
  await sends([wav], 'above it ', ' below it');
  await sends([zip, wma], 'above them ', ' below them');
  await sends([mp3, broken]);

  const player = (name) => page.locator('.audio-player', { has: page.locator(`.audio-player-name:text-is("${name}")`) });
  const quiet = async (theme) => {
    await page.evaluate((name) => { localStorage.setItem('seasonalThemesOff', '1'); localStorage.setItem('notificationPromptDismissed', 'can-enable'); localStorage.setItem('theme', name); localStorage.setItem('videoPrefs', '{"volume":0.4,"muted":false}'); }, theme);
    await page.goto(`${WEB}/dm/${ben.id}`);
    await player('tone.wav').waitFor();
    await rest(900);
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
      await app.place('sound tone.wav');
      await rest(1000);
    };
    const AWAY = [1050, 60];
    /** Where on its line, from 0 to 1. */
    const along = async (name, part) => { const [x, y, width, height] = await app.place(`along ${name}`); return [x + width * part, y + height / 2]; };

    for (const theme of themes) {
      mine.wear(theme, { video_loudness: { volume: 0.4, is_muted: false } });
      app = await start();
      const pair = async (what) => {
        const [ours, theirs] = [join(out, `${what}-${theme}-native.png`), join(out, `${what}-${theme}-today.png`)];
        await app.picture(ours);
        await page.screenshot({ path: theirs });
        // Without the window's own bar, which today's has around it.
        execFileSync('convert', [ours, '-crop', `${SIZE.width}x${SIZE.height - BAR}+0+${BAR}`, '+repage', ours]);
        console.log(`${what} ${theme}: ${sideBySide(ours, theirs, join(out, `${what}-${theme}.png`)).toFixed(2)} % differs`);
      };
      await Promise.all([quiet(theme), inChat()]);
      await Promise.all([page.mouse.move(AWAY[0], AWAY[1]), app.move([AWAY[0], AWAY[1] + BAR])]);
      await rest(500);
      await pair('sent');
      // Paused in the middle, and at another speed; the broken one is a file by now.
      const theirs = player('tone.wav');
      await player('broken.wav').locator('.audio-player-play').click();
      await app.click('play broken.wav');
      await Promise.all([app.gone('sound broken.wav'), page.waitForSelector('.attachment-file:has-text("broken.wav")')]);
      await theirs.locator('.audio-player-play').click();
      await page.waitForFunction(() => [...document.querySelectorAll('audio')].some((it) => it.currentTime > 0.2));
      await theirs.locator('.audio-player-play').click();
      await app.click('play tone.wav');
      await rest(900);
      await app.click('play tone.wav');
      const line = await theirs.locator('.audio-player-seek').boundingBox();
      await page.mouse.click(line.x + line.width / 2, line.y + line.height / 2);
      await app.click(await along('tone.wav', 0.5));
      await theirs.locator('button:has-text("1×")').click();
      await app.click('speed tone.wav');
      await Promise.all([page.mouse.move(AWAY[0], AWAY[1]), app.move([AWAY[0], AWAY[1] + BAR])]);
      await rest(700);
      await pair('paused');
    }

    if (process.argv.includes('--pictures')) return;
    mine.wear('dark', { video_loudness: { volume: 0.4, is_muted: false } });
    app = await start();
    await inChat();
    const env = { ...process.env, DISPLAY: display };
    /** How far along its line the accent's colour goes, from 0 to 1. */
    const at = async (name) => {
      const [x, y, width, height] = (await app.place(`along ${name}`)).map(Math.round);
      const pixels = execFileSync('import', ['-window', 'root', '-crop', `${width + 12}x1+${x - 6}+${y + Math.round(height / 2)}`, '+repage', '-depth', '8', 'rgb:-'], { env });
      let last = 0;
      for (let n = 0; n < width + 12; n++) {
        const [red, green, blue] = pixels.subarray(n * 3);
        if (Math.abs(red - 0x6a) + Math.abs(green - 0x52) + Math.abs(blue - 0xc9) < 24) last = n;
      }
      // Its dot goes 6 beyond it.
      return Math.max(0, last - 12) / width;
    };
    /** Its hint would lie over the line. */
    const press = async (target) => { await app.click(target); await app.move(AWAY); await rest(300); };
    const plays = async (name) => {
      await press(`play ${name}`);
      const from = await at(name);
      await until(`${name} to play`, async () => await at(name) > from + 0.02);
    };
    const stands = async (name) => { const was = await at(name); await rest(900); return Math.abs(await at(name) - was) < 0.01; };

    check(await at('tone.wav') < 0.01, 'it begins at its start');
    await plays('tone.wav');
    await plays(LONG);
    check(await stands('tone.wav'), 'the first stands still while the second plays');
    ok('one plays at a time');
    await press(`play ${LONG}`);
    check(await stands(LONG), 'it is paused');
    await press(await along(LONG, 0.5));
    await until('it to be in the middle', async () => Math.abs(await at(LONG) - 0.5) < 0.03);
    await app.key('Right');
    await until('it to be 5 seconds on', async () => Math.abs(await at(LONG) - 0.75) < 0.03);
    await app.key('Left');
    await until('it to be 5 seconds back', async () => Math.abs(await at(LONG) - 0.5) < 0.03);
    await app.drag(await along(LONG, 0.5), await along(LONG, 0.2), 200);
    await app.move(AWAY);
    await until('it to be dragged back', async () => Math.abs(await at(LONG) - 0.2) < 0.03);
    ok('it is paused, pressed along, dragged, and moved by keys');
    // 20 seconds: a tenth is 2 of them, or 1 at twice the speed.
    await press(`speed ${LONG}`);
    await press(`speed ${LONG}`);
    await press(`play ${LONG}`);
    await until('it to go on', async () => await at(LONG) > 0.22);
    const [since, was] = [Date.now(), await at(LONG)];
    await rest(3000);
    const speed = ((await at(LONG) - was) * 20) / ((Date.now() - since) / 1000);
    check(speed > 1.7 && speed < 2.3, `twice as fast is ${speed.toFixed(2)} times`);
    ok(`twice as fast is ${speed.toFixed(2)} times`);
    await press(await along(LONG, 0.97));
    await until('it to be at its start again', async () => await at(LONG) < 0.01);
    check(await stands(LONG), 'it stops at its end');
    ok('at its end it is at its start again');
    await app.click('play broken.wav');
    await app.gone('sound broken.wav');
    await app.place('save broken.wav');
    ok('one that is broken is a file');

    // What a webhook posts: the same player.
    const { id: guild } = await asked(page, 'POST', 'guilds', { name: 'Sounds' }).then((it) => it.guild ?? it);
    await page.goto(`${WEB}/guild/${guild}`);
    await page.waitForURL(/\/guild\/\d+\/\d+/);
    const channel = new URL(page.url()).pathname.split('/').pop();
    const hook = await asked(page, 'POST', `channels/${channel}/webhooks`, { name: 'Hook' }).then((it) => it.webhook ?? it);
    const form = new FormData();
    posted.forEach(({ name, buffer }, n) => form.append(`files[${n}]`, new Blob([buffer]), name));
    const answer = await fetch(`${API}/api/webhooks/${hook.id}/${hook.token}`, { method: 'POST', body: form });
    check(answer.ok, `the webhook posts (${answer.status})`);
    await app.click('guild Sounds');
    await app.place('sound e.flac');
    await rest(800);
    for (const { name } of posted) await plays(name);
    await app.picture(join(out, 'posted.png'), { moves: true });
    await player('e.flac').waitFor();
    await page.screenshot({ path: join(out, 'posted-today.png') });
    ok('what a webhook posts plays: OGG, Opus, M4A, AAC and FLAC');
  });

} catch (error) {
  await today.browser.contexts()[0]?.pages()[0]?.screenshot({ path: join(out, 'failed-today.png') }).catch(() => {});
  throw error;
} finally {
  await today.close();
}
