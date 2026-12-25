// Videos that fail: what the player does and says. Service workers are blocked, so encrypted
// videos play from a whole decrypted copy, as in the desktop app.
//   node e2e/serve.mjs &   then   node e2e/videoerrors.mjs [screenshot dir]
// Needs ffmpeg (makes the test video).
import { execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launchChrome, signUp, openChat, send } from './helpers.mjs';

const dir = process.argv[2];
if (dir) mkdirSync(dir, { recursive: true });
const shot = (page, name) => dir && page.screenshot({ path: `${dir}/${name}.png` });
const check = (ok, what) => {
  if (!ok) throw new Error(`FAILED: ${what}`);
  console.log(`ok: ${what}`);
};

// Big enough that the browser doesn't hold all of it in its own buffer.
const tmp = mkdtempSync(join(tmpdir(), 'voicaw-video-'));
execFileSync('ffmpeg', ['-loglevel', 'error', '-f', 'lavfi', '-i', 'testsrc2=size=1280x720:rate=30:duration=40',
  '-c:v', 'libx264', '-preset', 'ultrafast', '-b:v', '10M', '-minrate', '10M', '-maxrate', '10M', '-bufsize', '10M',
  '-x264-params', 'nal-hrd=cbr', '-pix_fmt', 'yuv420p', join(tmp, 'clip.mp4')]);
const video = readFileSync(join(tmp, 'clip.mp4'));

// Another site with videos; `down`: its connections drop. No CORS, as most sites.
let down = false;
const site = createServer((req, res) => {
  if (down) return req.socket.destroy();
  if (req.url.startsWith('/broken.mp4')) return res.writeHead(200, { 'Content-Type': 'video/mp4' }).end('not a video');
  const [, from, to] = /bytes=(\d+)-(\d*)/.exec(req.headers.range ?? '') ?? [];
  const start = Number(from ?? 0);
  const end = to ? Number(to) : video.length - 1;
  return res.writeHead(from ? 206 : 200, {
    'Content-Type': 'video/mp4', 'Accept-Ranges': 'bytes', 'Content-Length': end - start + 1,
    ...(from ? { 'Content-Range': `bytes ${start}-${end}/${video.length}` } : {}),
  }).end(video.subarray(start, end + 1));
});
await new Promise((resolve) => site.listen(0, '127.0.0.1', resolve));
const SITE = `http://127.0.0.1:${site.address().port}`;

const browser = await launchChrome();
try {
  const alice = await signUp(browser, 'alice', { viewport: { width: 1100, height: 750 }, serviceWorkers: 'block' });
  const bob = await signUp(browser, 'bob', { viewport: { width: 1100, height: 750 }, serviceWorkers: 'block' });
  await openChat(alice.page, bob.id);
  await openChat(bob.page, alice.id);
  const { page } = bob;
  const row = (text) => page.locator('.each-dm-message-wrapper', { hasText: text });
  const videoState = (text) => row(text).locator('video').evaluate((v) => ({ src: v.src, time: v.currentTime, paused: v.paused }));
  const until = async (what, fn, ms = 20000) => {
    const end = Date.now() + ms;
    while (!(await fn().catch(() => false))) {
      if (Date.now() > end) throw new Error(`FAILED: ${what}`);
      await page.waitForTimeout(150);
    }
    console.log(`ok: ${what}`);
  };

  // An encrypted video, its decrypted copy taken away while it's paused near the end.
  const [chooser] = await Promise.all([
    alice.page.waitForEvent('filechooser'),
    alice.page.click('.attach-button').then(() => alice.page.click('text=Upload a file')),
  ]);
  await chooser.setFiles(join(tmp, 'clip.mp4'));
  await alice.page.waitForTimeout(1500);
  await send(alice.page, 'watch this');
  await row('watch this').locator('.video-big-play').click();
  await until('plays from a whole decrypted copy', async () => (await videoState('watch this')).time > 1);
  const before = await videoState('watch this');
  check(before.src.startsWith('blob:'), 'as in the desktop app (no streaming)');
  await row('watch this').locator('video').evaluate(async (v) => {
    v.currentTime = 35;
    await new Promise((resolve) => { v.addEventListener('seeked', resolve, { once: true }); });
    v.pause();
    URL.revokeObjectURL(v.src);
    v.currentTime = 10;
    v.play().catch(() => {});
  });
  await until('downloaded again by itself, playing on from the same point', async () => {
    const now = await videoState('watch this');
    return now.src !== before.src && now.time > 10.5 && now.time < 25 && !now.paused;
  }, 30000);
  check(await row('watch this').locator('.video-error').count() === 0, 'no error shown');

  // A link's video whose site can't be reached, then can.
  down = true;
  await send(alice.page, `${SITE}/clip.mp4`);
  const linked = row('/clip.mp4').or(page.locator('.each-dm-message-wrapper').last()).last();
  const error = linked.locator('.video-error');
  await error.waitFor({ timeout: 20000 });
  check((await error.textContent()).includes("Couldn't load this video"), "a site that's down: couldn't load");
  await shot(page, '1-couldnt-load');
  down = false;
  await error.getByRole('button', { name: 'Retry' }).click();
  await until('Retry plays it', async () => linked.locator('video').evaluate((v) => v.currentTime > 0.5));

  // One that isn't a video at all.
  await send(alice.page, `${SITE}/broken.mp4`);
  const broken = page.locator('.each-dm-message-wrapper').last().locator('.video-error');
  await until("a file that isn't a video: can't play", async () => (await broken.textContent({ timeout: 500 })).includes("can't play in this browser"));
  await shot(page, '2-cant-play');
  console.log('videoerrors: all ok');
} finally {
  await browser.close();
  site.closeAllConnections();
  site.close();
  rmSync(tmp, { recursive: true });
}
