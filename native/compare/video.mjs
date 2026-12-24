// An encrypted video in the window (app/src/video.rs): playing, pausing, seeking, two sizes. The samples say
// what's in them: decoder/tests/samples/make.sh.
//   cargo build -p voicaw-decoder -p voicaw-app --features voicaw-app/drive --bins --example video
//   node compare/video.mjs [folder for the pictures]
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { load } from '../vectors/app.mjs';
import { SIZE, startNative, until } from './drive.mjs';

const folder = mkdtempSync(join(tmpdir(), 'voicaw-video-'));
const out = process.argv[2] ?? folder;
const { encryptChunkedAttachment } = await load(['services/chunkedAttachment']);

async function open(name, check) {
  const whole = readFileSync(fileURLToPath(new URL(`../decoder/tests/samples/${name}`, import.meta.url)));
  const { blob, key, nonce } = await encryptChunkedAttachment(new Blob([whole]));
  const file = join(folder, `${name}.encrypted`);
  writeFileSync(file, new Uint8Array(await blob.arrayBuffer()));
  // No speakers here (compare/video.py has some), and never the computer's own.
  const app = await startNative({
    program: 'examples/video', args: [file, key, nonce, String(whole.length)],
    env: { XDG_RUNTIME_DIR: folder, PULSE_SERVER: '', ALSA_CONFIG_PATH: '/dev/null', DBUS_SESSION_BUS_ADDRESS: '' },
  });
  const status = async () => {
    const before = app.log().length;
    await app.key('x');
    return until('how it is', () => app.log().slice(before).match(/Status \{.*at: (.*?), playing: (\w+), waiting: (\w+), ended: (\w+), failed: (\w+).*\n/)?.slice(1));
  };
  const is = (what, wanted) => until(what, async () => wanted(await status()));
  /** Its colours at places across and down it, from 0 to 1. */
  const look = async (picture, places, box) => {
    const path = join(out, `video-${picture}.png`);
    await app.picture(path);
    const [left, top, width, height] = box ?? await app.place('video');
    return places.map(([x, y]) => [...execFileSync('convert', [path, '-crop', `1x1+${Math.round(left + x * width)}+${Math.round(top + y * height)}`, '-depth', '8', 'rgb:-'])]);
  };
  const shown = () => [...app.log().matchAll(/bench picture (\d+) /g)].map((found) => Number(found[1]));
  try {
    await check({ app, is, look, shown });
  } finally {
    await app.close();
  }
}

const near = (what, colour, wanted) => {
  if (colour.some((part, at) => Math.abs(part - wanted[at]) > 14)) throw new Error(`${what} is ${colour}, not ${wanted}`);
};
const grey = (number) => Array(3).fill(8 * (number + 1));
const RED = [255, 0, 0];

try {
  await open('h264.mp4', async ({ app, is, look, shown }) => {
    await until('the first picture', () => shown().length === 1);
    const [corner, middle] = await look('first', [[0.1, 0.1], [0.6, 0.6]]);
    near('the corner', corner, RED);
    near('the first picture', middle, grey(0));
    await app.key('space');
    await is('the end', ([, playing, waiting, ended]) => playing === 'false' && waiting === 'false' && ended === 'true');
    const played = shown().slice(1);
    if (played.length < 25 || played.at(-1) !== 1160 || played.some((at, n) => n && at <= played[n - 1])) throw new Error(`played ${played}`);
    near('the last picture', (await look('last', [[0.6, 0.6]]))[0], grey(29));
    await app.key('Left');
    await is('back to 700 ms', ([at]) => /^7\d\d(\.\d+)?ms$/.test(at));
    near('the picture there', (await look('back', [[0.6, 0.6]]))[0], grey(17));
  });
  await open('big-h264.mp4', async ({ app, look, shown }) => {
    await until('the first picture', () => shown().length === 1);
    await app.key('Right');
    await until('the one at 500 ms', () => shown().includes(480));
    near('it', (await look('small', [[0.6, 0.6]]))[0], grey(12));
    const before = shown().length;
    await app.key('f');
    await until('it to be made again, bigger', () => shown().length > before);
    const height = SIZE.width * 9 / 16;
    const inside = [[0.1, 0.1], [0.6, 0.6], [0.245, 0.24], [0.255, 0.26]];
    const [corner, middle, red, notRed] = await look('big', inside, [0, (SIZE.height - height) / 2, SIZE.width, height]);
    near('the corner', corner, RED);
    near('the middle', middle, grey(12));
    // Sharp: a hundredth of it apart.
    near('inside the red', red, RED);
    near('just outside it', notRed, grey(12));
  });
  for (const name of ['left.mov', 'sound.ogg', 'make.sh']) {
    await open(name, async ({ app, is, look, shown }) => {
      if (name === 'left.mov') {
        await until('the first picture', () => shown().length === 1);
        const [corner, beside] = await look('upright', [[0.38, 0.9], [0.2, 0.5]]);
        near('the corner of an upright one', corner, RED);
        near('beside it', beside, (await look('upright', [[1.5, 0.5]]))[0]);
      } else if (name === 'sound.ogg') {
        await app.key('space');
        await is('the end of a sound', ([, , , ended]) => ended === 'true');
      } else {
        await is('it to say it can\'t', ([, , , , failed]) => failed === 'Some');
      }
    });
  }
  console.log('video: all good');
} finally {
  rmSync(folder, { recursive: true });
}
