// Typing with a real input method (Japanese: fcitx5 and Anthy, in a container), a Thai keyboard
// and dead keys: node native/compare/ime.mjs <folder for the pictures> (after: cargo build
// --features drive --example box; docker build -t voicaw-native-ime native/compare/ime)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startNative, until } from './drive.mjs';

const out = process.argv[2] ?? '.';
const folder = mkdtempSync(join(tmpdir(), 'voicaw-ime-'));
writeFileSync(join(folder, 'texts.json'), '[]');
const docker = (...args) => execFileSync('docker', args, { stdio: ['ignore', 'pipe', 'inherit'] }).toString();
const pause = (ms) => new Promise((resolve) => { setTimeout(resolve, ms); });

/** Runs `check` with the box on a screen, and the text it says it has. */
async function withBox(options, check) {
  const app = await startNative({ program: 'examples/box', args: [join(folder, 'texts.json')], size: { width: 500, height: 260 }, ...options });
  const now = () => app.log().split('\n').findLast((line) => line.startsWith('now '))?.slice(4) ?? '""';
  const has = async (wanted) => {
    try {
      await until('the text', () => JSON.parse(now()) === wanted, 3000);
    } catch {
      await app.picture(join(out, 'ime-wrong.png'));
      throw new Error(`It has ${now()}, not ${JSON.stringify(wanted)}`);
    }
    // And it stays that.
    await pause(150);
    if (JSON.parse(now()) !== wanted) throw new Error(`It went on to ${now()} from ${JSON.stringify(wanted)}`);
  };
  try {
    await check(app, has);
  } finally {
    await app.close();
  }
}
const keyboard = (...layout) => (display) => execFileSync('setxkbmap', ['-display', display, ...layout]);

try {
  await withBox({ first: keyboard('th') }, async (app, has) => {
    await app.type('สวัสดีครับ ที่นี่');
    await has('สวัสดีครับ ที่นี่');
    // One mark at a time.
    await app.key('BackSpace');
    await has('สวัสดีครับ ที่นี');
    await app.key('ctrl+BackSpace');
    await app.picture(join(out, 'ime-thai.png'));
  });
  console.log('Thai keyboard: fine');

  await withBox({ first: keyboard('us', '-variant', 'intl') }, async (app, has) => {
    await app.type('caf');
    await app.key('dead_acute');
    await app.type('e na');
    await app.key('shift+dead_diaeresis');
    await app.type('i');
    await has('café naï');
    await app.key('dead_acute');
    await app.key('dead_acute');
    await has('café naï´');
  });
  console.log('Dead keys: fine');

  // Two ways: composing in the box, or in the input method's own window (fcitx5's own default for
  // X), which gives the box only the finished text.
  for (const inBox of [true, false]) {
    // Each its own name: the last one may still be on its way out.
    const container = `voicaw-ime-${process.pid}-${inBox}`;
    const first = async (display) => {
      const settings = `mkdir -p ~/.config/fcitx5/conf && echo UseOnTheSpot=${inBox ? 'True' : 'False'} > ~/.config/fcitx5/conf/xim.conf`;
      docker('run', '-d', '--rm', '--name', container, '--network', 'none', '-e', `DISPLAY=${display}`, '-v', '/tmp/.X11-unix:/tmp/.X11-unix', 'voicaw-native-ime', 'sh', '-c', `${settings} && exec dbus-run-session fcitx5 --disable=wayland,waylandim,notificationitem,kimpanel`);
      await until('the input method', () => execFileSync('xprop', ['-display', display, '-root', 'XIM_SERVERS']).includes('fcitx'), 20000);
      // Its Japanese part is loaded a second later.
      await until('Japanese', () => execFileSync('sh', ['-c', `docker logs ${container} 2>&1`]).includes('Loaded addon anthy'), 20000);
    };
    const composing = (text, without) => (inBox ? text : without);
    const name = inBox ? 'in-box' : 'own-window';
    try {
      await withBox({ first, env: { XMODIFIERS: '@im=fcitx' } }, async (app, has) => {
        await pause(300);
        await app.type('nihongo');
        await has(composing('にほんご', ''));
        await app.picture(join(out, `ime-composing-${name}.png`));
        await app.key('space');
        await pause(300);
        await app.picture(join(out, `ime-converting-${name}.png`));
        await app.key('Return');
        await has('日本語');
        if (app.log().includes('submitted')) throw new Error('Enter sent the message instead of ending the conversion');
        // In the middle of text, then given up.
        await app.key('Left');
        await app.type('ka');
        await has(composing('日本か語', '日本語'));
        await app.key('Escape');
        await app.key('Escape');
        await has('日本語');
        await app.type('ki');
        await app.key('Return');
        await has('日本き語');
        await app.key('ctrl+z');
        await has('日本語');
        await app.key('Return');
        await until('it to be sent', () => app.log().includes('submitted'));
      });
    } finally {
      docker('rm', '-f', container);
    }
    console.log(`Japanese input method, composing ${inBox ? 'in the box' : 'in its own window'}: fine`);
  }

  // One that starts after the app, ends while composing, and starts again.
  const container = `voicaw-ime-${process.pid}-again`;
  const start = async (display) => {
    const settings = 'mkdir -p ~/.config/fcitx5/conf && echo UseOnTheSpot=True > ~/.config/fcitx5/conf/xim.conf';
    docker('run', '-d', '--rm', '--name', container, '--network', 'none', '-e', `DISPLAY=${display}`, '-v', '/tmp/.X11-unix:/tmp/.X11-unix', 'voicaw-native-ime', 'sh', '-c', `${settings} && exec dbus-run-session fcitx5 --disable=wayland,waylandim,notificationitem,kimpanel`);
    await until('Japanese', () => execFileSync('sh', ['-c', `docker logs ${container} 2>&1`]).includes('Loaded addon anthy'), 20000);
    await pause(500);
  };
  let display;
  try {
    await withBox({ first: (it) => { display = it; }, env: { XMODIFIERS: '@im=fcitx' } }, async (app, has) => {
      await app.type('a ');
      await has('a ');
      await start(display);
      await app.type('ka');
      await has('a か');
      docker('rm', '-f', container);
      await pause(300);
      await app.type('b');
      await has('a かb');
      await start(display);
      await app.type('ki');
      await has('a かbき');
      await app.key('Return');
      await app.type('ku');
      await app.key('Return');
      await has('a かbきく');
    });
  } finally {
    docker('rm', '-f', container);
  }
  console.log('An input method that starts later, and again: fine');
} finally {
  rmSync(folder, { recursive: true });
}
