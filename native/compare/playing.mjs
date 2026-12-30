// A YouTube video played in a message, on a site of this script's in place of YouTube's:
// node native/compare/playing.mjs <folder for the pictures> [theme]    (after: cargo build -p voicaw-app --features drive --example chat)
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import http from 'node:http';
import { join } from 'node:path';
import { until } from './drive.mjs';
import { check, pair, wait } from './pair.mjs';

const [out = '.', theme = 'dark'] = process.argv.slice(2);
const SITE = 3363;
const asked = [];
// What happened in the page.
const did = [];
const page = `<!doctype html><body style="margin:0;background:#c02020;overflow:hidden">
<video autoplay loop src="/video.webm" style="position:absolute;left:25%;width:50%;top:25%;height:50%;object-fit:fill"></video><script>
const did = (...what) => fetch('/did?' + encodeURIComponent(JSON.stringify(what)));
onmousedown = (e) => { document.body.style.background = '#2020c0'; did('pressed', e.clientX, e.clientY); };
onkeydown = (e) => { did('key', e.key); if (e.key === 'f') document.documentElement.requestFullscreen(); };
document.onfullscreenchange = () => did('full', !!document.fullscreenElement);
onresize = () => did('size', innerWidth, innerHeight);
did('size', innerWidth, innerHeight);
</script>`;
const video = readFileSync(join(import.meta.dirname, '../decoder/tests/samples/vp8.webm'));
const site = http.createServer((request, response) => {
  if (request.url.startsWith('/did?')) did.push(JSON.parse(decodeURIComponent(request.url.slice(5))));
  else if (request.url.startsWith('/embed/')) asked.push([request.url, request.headers.referer]);
  const isVideo = request.url === '/video.webm';
  // To play it again it's asked for from somewhere in it.
  const from = isVideo && /^bytes=(\d+)-/.exec(request.headers.range ?? '')?.[1];
  if (from) response.writeHead(206, { 'content-type': 'video/webm', 'content-range': `bytes ${from}-${video.length - 1}/${video.length}` }).end(video.subarray(+from));
  else response.writeHead(200, { 'content-type': isVideo ? 'video/webm' : 'text/html', 'accept-ranges': 'bytes' }).end(isVideo ? video : page);
}).listen(SITE, '127.0.0.1');
const { ann, does, open, close } = await pair(3360, ':123');
// Nothing goes out, YouTube's thumbnail isn't there, and nothing is heard.
const nowhere = { GST_PLUGIN_FEATURE_RANK: 'fakeaudiosink:MAX', http_proxy: 'http://127.0.0.1:9', https_proxy: 'http://127.0.0.1:9', no_proxy: '127.0.0.1,localhost' };
const has = (what, is) => until(what, () => did.find(is)).catch(() => { throw new Error(`Not so: ${what}. ${JSON.stringify(did)}`); })
  .then((found) => { console.log(`  ok   ${what}`); return found; });
// Of this script's app: another check may have some.
const players = () => {
  const all = execFileSync('ps', ['-eo', 'pid=,ppid=,args=']).toString().split('\n').map((one) => /^ *(\d+) +(\d+) (.*)$/.exec(one)).filter(Boolean);
  const ours = new Set([`${process.pid}`]);
  for (let size = 0; size !== ours.size;) { size = ours.size; for (const [, id, parent] of all) if (ours.has(parent)) ours.add(id); }
  return all.filter(([, id, , what]) => ours.has(id) && what.endsWith(' --web-player')).length;
};
let app;
try {
  await does('write', ann, 'look https://www.youtube.com/watch?v=abcdefghijk');
  app = await open('one', theme, '', { ...nowhere, PLAYERS: `http://127.0.0.1:${SITE}` });
  await app.shows('the chat', ([, , texts]) => texts.length === 1);
  await wait(500);
  const picture = async (name) => { const path = join(out, `playing-${theme}-${name}.png`); await wait(300); await app.picture(path, { moves: true }); return path; };
  const colour = (path, [x, y]) => execFileSync('convert', [path, '-crop', `1x1+${Math.round(x)}+${Math.round(y)}`, '-format', '%[hex:u.p{0,0}]', 'info:']).toString().slice(0, 6);
  await picture('before');
  check(!asked.length && !players(), 'nothing is started for a video that nobody plays');
  await app.click('youtube');
  const at = await app.place('player');
  await has('it is there, as large as its place', ([what, width, height]) => what === 'size' && Math.abs(width - at[2]) <= 1 && Math.abs(height - at[3]) <= 1);
  check(JSON.stringify(asked) === '[["/embed/abcdefghijk?autoplay=1","https://app.voicaw.com/"]]', 'it is asked for once, by its address');
  const corner = [at[0] + 30, at[1] + 30];
  await until('its picture', async () => colour(await picture('plays'), corner) === 'C02020');

  await app.click(corner);
  await has('a click gets to it, where it was', ([what, x, y]) => what === 'pressed' && Math.abs(x - 30) <= 1 && Math.abs(y - 30) <= 1);
  await app.key('k');
  await has('and keys', ([what, key]) => what === 'key' && key === 'k');
  check(colour(await picture('pressed'), corner) === '2020C0', 'and what they change is seen');

  // Moved up by what comes under it, and still the same one.
  await does('write', ann, 'And?');
  await app.shows('another message', ([, , texts]) => texts.length === 2);
  await wait(500);
  const now = await app.place('player');
  check(now[1] < at[1], 'it moves with its message');
  check(colour(await picture('moved'), [now[0] + 30, now[1] + 30]) === '2020C0' && asked.length === 1, 'and goes on');
  await app.click('add');
  await app.place('menu');
  await picture('menu');
  await app.key('Escape');
  await app.gone('menu');

  await app.click([now[0] + 40, now[1] + 30]);
  did.length = 0;
  await app.key('f');
  await has('full screen', ([what, is]) => what === 'full' && is);
  await has('as large as the screen', ([what, width, height]) => what === 'size' && width === 620 && height === 832);
  await wait(500);
  execFileSync('import', ['-window', 'root', join(out, `playing-${theme}-full.png`)], { env: { ...process.env, DISPLAY: ':123' } });
  await app.key('Escape');
  await has('Escape leaves it', ([what, is]) => what === 'full' && !is);
  await has('and it is in its place again', ([what, width]) => what === 'size' && Math.abs(width - at[2]) <= 1);
  await picture('after');

  check(players() === 1, 'one process');
  await app.click('message-box');
  await app.key('F6');
  await until('it to end with the chat', () => players() === 0);
  console.log('all good');
} catch (error) {
  await app?.picture(join(out, 'playing-failed.png')).catch(() => {});
  console.log(JSON.stringify(did), JSON.stringify(asked), app?.log().split('\n').slice(-5).join('\n').slice(-1200));
  throw error;
} finally {
  await app?.close();
  await close();
  site.close();
}
