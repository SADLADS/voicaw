// A sound server of its own, with a microphone that hears what's played in the "room". The computer's isn't touched.
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { until } from './drive.mjs';

/** Somebody speaking: 48000 a second, one channel. */
export const SAID = fileURLToPath(new URL('../vectors/data/sound-in.s16', import.meta.url));

/** `folder`: for its own files. `env`: what a program needs to use it. */
export async function quietRoom(folder) {
  mkdirSync(join(folder, 'pulse'), { mode: 0o700 });
  const socket = join(folder, 'pulse/native');
  const env = { XDG_RUNTIME_DIR: folder, PULSE_SERVER: `unix:${socket}`, ALSA_CONFIG_PATH: '/dev/null' };
  const all = { ...process.env, ...env, HOME: folder, XDG_CONFIG_HOME: join(folder, 'config') };
  const children = [];
  const start = (...command) => { const child = spawn(command[0], command.slice(1), { env: all, stdio: 'ignore' }); children.push(child); return child; };
  const pactl = (...what) => execFileSync('pactl', what, { env: all, stdio: ['ignore', 'pipe', 'ignore'] }).toString();
  const close = async () => {
    for (const child of children.reverse()) if (child.exitCode === null && child.signalCode === null) { child.kill(); await once(child, 'exit'); }
  };
  const listeners = () => pactl('list', 'short', 'source-outputs').split('protocol-native').length - 1;
  try {
    start('pulseaudio', '-n', '--daemonize=no', '--exit-idle-time=-1', '--use-pid-file=no', '-L', `module-native-protocol-unix auth-anonymous=1 socket=${socket}`);
    await until('a sound server', () => { try { return pactl('info'); } catch { return false; } });
    pactl('load-module', 'module-null-sink', 'sink_name=room', 'rate=48000', 'channels=1');
    pactl('load-module', 'module-null-sink', 'sink_name=speakers', 'rate=48000');
    pactl('load-module', 'module-remap-source', 'master=room.monitor', 'source_name=mic');
    pactl('set-default-sink', 'speakers');
    pactl('set-default-source', 'mic');
    // A pretend one that nobody listens to takes up to two seconds to begin: somebody always does.
    start('parec', '--raw', '--latency-msec=10', '--device=mic', '/dev/null');
    await until('the room', () => listeners() === 1);
  } catch (error) {
    await close();
    throw error;
  }
  return {
    env,
    close,
    /** So many times over, unless it's killed. */
    speaks: (times = 1) => {
      const said = join(folder, `said-${times}`);
      writeFileSync(said, Buffer.concat(Array(times).fill(readFileSync(SAID))));
      return start('paplay', '--raw', '--rate=48000', '--channels=1', '--format=s16le', '--device=room', said);
    },
    /** Another program plays a tone on the speakers, until it's killed or for two minutes. */
    program: () => {
      const tone = join(folder, 'tone');
      const samples = Int16Array.from({ length: 2 * 60 * 48000 }, (_, at) => 0.25 * 32767 * Math.sin((at % 480) * 2 * Math.PI * 7 / 480));
      writeFileSync(tone, Buffer.from(samples.buffer));
      return start('paplay', '--raw', '--rate=48000', '--channels=1', '--format=s16le', '--device=speakers', tone);
    },
    /** The loudest that comes out of the speakers meanwhile, 1 being as loud as they go. */
    loudest: async (ms) => {
      const ears = spawn('timeout', [String(ms / 1000), 'parec', '--raw', '--rate=48000', '--channels=1', '--format=s16le', '--latency-msec=20', '--device=speakers.monitor'], { env: all, stdio: ['ignore', 'pipe', 'ignore'] });
      const parts = [];
      ears.stdout.on('data', (part) => parts.push(part));
      await once(ears, 'close');
      const heard = Buffer.concat(parts);
      let most = 0;
      for (let at = 0; at + 1 < heard.length; at += 2) most = Math.max(most, Math.abs(heard.readInt16LE(at)));
      return most / 32768;
    },
    /** Whether somebody else hears the microphone. */
    listens: () => listeners() === 2,
    plays: () => pactl('list', 'short', 'sink-inputs').includes('protocol-native'),
    /** There's no sound any more. */
    falls: () => children[0].kill(),
  };
}

/** The loudest that a page of today's app hears of somebody else in its call within 1.5 s: of whoever's the first, or of all that comes. */
export const level = (page, all = false) => page.evaluate(async (all) => {
  const elements = [...document.querySelectorAll('[data-voice-audio] audio')].filter((it) => it.srcObject).slice(0, all ? undefined : 1);
  if (!elements.length) return -1;
  const context = new AudioContext();
  const analyser = context.createAnalyser();
  analyser.fftSize = 2048;
  for (const element of elements) context.createMediaStreamSource(element.srcObject).connect(analyser);
  const samples = new Float32Array(analyser.fftSize);
  let most = 0;
  for (let i = 0; i < 40; i += 1) {
    await new Promise((done) => { setTimeout(done, 40); });
    analyser.getFloatTimeDomainData(samples);
    for (const one of samples) most = Math.max(most, Math.abs(one));
  }
  await context.close();
  return most;
}, all);
