// The Android app's ringtone (res/raw/ringtone.wav, the "Incoming calls" channel's sound): the
// app's own Incoming ring (client/src/sounds/soundList.js `incomingRing`), drawn the way
// sounds.js draws a 'flat' tone, one repeat long (`every`), so the phone ringing sounds like the
// app ringing. Android loops it while the call rings (FLAG_INSISTENT).
//   node mobile/ringtone.mjs   (after changing the Incoming ring; a test checks the file matches)
import { writeFileSync } from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';
import { SOUNDS } from '../client/src/sounds/soundList.js';

const RATE = 24000;
// The tone's loudest point, of full scale: the in-app tone is quiet (the user's volume and the
// page's other sounds go on top), a ringtone is heard across a room.
const PEAK = 0.7;

export function ringtoneWav(sound = SOUNDS.incomingRing) {
  const { notes, wave = 'sine', shape = 'flat' } = sound.tone;
  if (wave !== 'sine' || shape !== 'flat') throw new Error('Only flat sine tones are drawn here');
  const length = Math.round((sound.every / 1000) * RATE);
  const mix = new Float64Array(length);
  const start = 0.02; // as sounds.js: ctx.currentTime + 0.02
  for (const [at, frequency, seconds] of notes) {
    const from = start + at;
    const to = from + seconds;
    for (let i = Math.floor(from * RATE); i < Math.min(length, Math.ceil(to * RATE)); i++) {
      const time = i / RATE;
      if (time < from || time > to) continue;
      // Up over 20 ms, held, down over the last 50 ms.
      const gain = Math.min(1, (time - from) / 0.02, (to - time) / 0.05);
      mix[i] += Math.max(0, gain) * Math.sin(2 * Math.PI * frequency * (time - from));
    }
  }
  const loudest = mix.reduce((max, value) => Math.max(max, Math.abs(value)), 0) || 1;
  const data = Buffer.alloc(length * 2);
  for (let i = 0; i < length; i++) data.writeInt16LE(Math.round((mix[i] / loudest) * PEAK * 32767), i * 2);
  // A 16-bit mono PCM WAV.
  const header = Buffer.alloc(44);
  header.write('RIFF', 0);
  header.writeUInt32LE(36 + data.length, 4);
  header.write('WAVE', 8);
  header.write('fmt ', 12);
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(1, 20);
  header.writeUInt16LE(1, 22);
  header.writeUInt32LE(RATE, 24);
  header.writeUInt32LE(RATE * 2, 28);
  header.writeUInt16LE(2, 32);
  header.writeUInt16LE(16, 34);
  header.write('data', 36);
  header.writeUInt32LE(data.length, 40);
  return Buffer.concat([header, data]);
}

export const RINGTONE_PATH = path.join(path.dirname(fileURLToPath(import.meta.url)), 'android/app/src/main/res/raw/ringtone.wav');

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  writeFileSync(RINGTONE_PATH, ringtoneWav());
  console.log(`Wrote ${RINGTONE_PATH}`);
}
