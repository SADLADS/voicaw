// How high today's app draws a voice message, for client/src/voice_message.rs: node native/vectors/voice.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const { relativeLevels, waveformFrom } = await load(['services/voiceMessage']);
// As good as chance, and the same every time.
let seed = 7;
const next = () => { seed = (seed * 48271) % 2147483647; return seed / 2147483647; };
const some = (count, loudest) => Array.from({ length: count }, () => next() * loudest);
const all = [[], [0.2], [0, 0, 0], some(10, 0.01), some(40, 0.3), some(64, 0.5), some(65, 1.4), some(200, 0.2).map((it, n) => (n % 40 < 10 ? 0 : it)), some(777, 0.08), [-0.1, 0.1]];
const out = all.map((loud) => ({ loud, heights: relativeLevels(loud), waveform: [...waveformFrom(loud)] }));
writeFileSync(new URL('data/voice.json', import.meta.url), `${JSON.stringify(out)}\n`);
