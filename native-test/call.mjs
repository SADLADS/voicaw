// Chrome with the app's own livekit-client in an encrypted call with the Rust test (call/): does
// each see the other's video, and nothing with a wrong key?   OUT=<dir> node native-test/call.mjs
// Needs e2e/serve.mjs running, an Xvfb on DISPLAY and call/ built.
import { createServer } from 'http';
import { randomBytes } from 'crypto';
import { readFileSync } from 'fs';
import { spawn } from 'child_process';
import { AccessToken } from 'livekit-server-sdk';
import { launchChrome, livekitInfoPath } from '../e2e/helpers.mjs';

const dist = new URL('../node_modules/livekit-client/dist/', import.meta.url);
const info = JSON.parse(readFileSync(livekitInfoPath(), 'utf8'));
const files = { '/lk.js': 'livekit-client.umd.js', '/worker.js': 'livekit-client.e2ee.worker.js' };
const http = createServer((req, res) => {
  res.setHeader('Content-Type', files[req.url] ? 'text/javascript' : 'text/html');
  res.end(files[req.url] ? readFileSync(new URL(files[req.url], dist)) : '<script src="/lk.js"></script><video id="v" autoplay muted></video>');
}).listen(0);
const token = (room, identity) => {
  const t = new AccessToken(info.key, info.secret, { identity });
  t.addGrant({ roomJoin: true, room, canPublish: true, canSubscribe: true });
  return t.toJwt();
};
const browser = await launchChrome();

async function call(label, sameKey) {
  console.log(`\n== ${label}`);
  const room = `native-${label.replace(/\W+/g, '-')}`;
  const key = randomBytes(32);
  const page = await browser.newPage();
  page.on('pageerror', (e) => console.log('page error:', e.message));
  await page.goto(`http://localhost:${http.address().port}/`);
  await page.evaluate(async ({ url, jwt, bytes }) => {
    const lk = window.LivekitClient;
    const keyProvider = new lk.ExternalE2EEKeyProvider();
    await keyProvider.setKey(new Uint8Array(bytes).buffer);
    const room = new lk.Room({ encryption: { keyProvider, worker: new Worker('/worker.js') } });
    room.on('trackSubscribed', (track) => track.attach(document.getElementById('v')));
    await room.connect(url, jwt);
    await room.setE2EEEnabled(true);
    // Plain orange video, so the other side can tell it decoded the right picture.
    const canvas = Object.assign(document.createElement('canvas'), { width: 640, height: 360 });
    const ctx = canvas.getContext('2d');
    setInterval(() => { ctx.fillStyle = '#ff8000'; ctx.fillRect(0, 0, 640, 360); }, 50);
    await room.localParticipant.publishTrack(canvas.captureStream(20).getVideoTracks()[0], { source: 'camera', simulcast: false, videoCodec: 'vp8' });
  }, { url: info.url, jwt: await token(room, 'browser'), bytes: [...key] });
  const native = spawn(new URL('call/target/release/voicaw-native-call-test', import.meta.url).pathname,
    [info.url, await token(room, 'native'), (sameKey ? key : randomBytes(32)).toString('hex'), '14'], { stdio: ['ignore', 'inherit', 'inherit'] });
  await new Promise((resolve) => setTimeout(resolve, 11000));
  const seen = await page.evaluate(() => {
    const v = document.getElementById('v');
    const q = v.getVideoPlaybackQuality();
    return { size: `${v.videoWidth}x${v.videoHeight}`, frames: q.totalVideoFrames };
  });
  console.log('browser sees:', seen);
  if (seen.frames) await page.locator('#v').screenshot({ path: `${process.env.OUT}/call-${sameKey ? 'right' : 'wrong'}-key.png` });
  await new Promise((resolve) => native.on('exit', resolve));
  await page.close();
}
try {
  await call('same key', true);
  await call('wrong key', false);
} finally {
  await browser.close();
  http.close();
}
