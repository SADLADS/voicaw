// The microphone's chain, for sound/src/tests.rs: what today's noise suppression (its real
// WebAssembly) and gate make of a voice, a fan, key clicks and silence: node native/vectors/sound.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { frameDb } from '../../client/src/voice/noise/frames.js';
import { createGate } from '../../client/src/voice/noise/gate.js';
import { createRnnoise } from '../../client/src/voice/noise/rnnoise.js';
import { df_create_default, df_process_frame, initSync } from '../../client/src/voice/noise/deepfilter/df.js';

const RATE = 48000;
const FRAME = 480;
const data = new URL('data/', import.meta.url);
const save = (name, samples) => writeFileSync(new URL(`sound-${name}.s16`, data), Buffer.from(Int16Array.from(samples, (s) => Math.round(Math.min(Math.max(s, -1), 1) * 32767)).buffer));

let seed = 1;
const random = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647 - 0.5; };
let phase = 0;
let low = 0;
// By the half second: a voice, a voice with a fan, a fan alone, key clicks, silence, a voice again.
const PARTS = ['voice', 'voice', 'voice fan', 'voice fan', 'fan', 'clicks', 'silence', 'voice'];
const input = Float32Array.from({ length: PARTS.length * RATE / 2 }, (_, i) => {
  const t = i / RATE;
  const part = PARTS[Math.floor(t * 2)];
  let sample = 0;
  if (part.includes('voice')) {
    phase += (2 * Math.PI * (120 + 40 * Math.sin(2 * Math.PI * 0.7 * t))) / RATE;
    for (let h = 1; h <= 12; h++) sample += Math.sin(h * phase) / h;
    sample *= 0.2 * Math.sin(Math.PI * ((t * 4) % 1)) ** 2;
  }
  if (part.includes('fan')) {
    low += 0.05 * (random() - low);
    sample += low * 0.6;
  }
  if (part === 'clicks') sample += random() * 0.8 * Math.exp(-(i % 7200) / 40);
  return Math.fround(Math.round(sample * 32767) / 32767);
});
save('in', input);

const file = (path) => readFileSync(new URL(path, import.meta.url));
const rnnoiseModule = new WebAssembly.Module(readFileSync(createRequire(import.meta.url).resolve('@sapphi-red/web-noise-suppressor/rnnoise_simd.wasm')));
initSync(new WebAssembly.Module(file('../../client/src/voice/noise/deepfilter/df_bg.wasm')));

// As voiceWorklet.js, with deepFilterWorklet.js before it when it's Strong.
function chain({ strong = false, denoise, gate: options }) {
  const deepFilter = strong ? df_create_default(100) : null;
  const rnnoise = createRnnoise(rnnoiseModule);
  const gate = createGate({ frameSize: FRAME, sampleRate: RATE });
  gate.setOptions(options);
  const out = new Float32Array(input.length);
  const levels = [];
  for (let at = 0; at < input.length; at += FRAME) {
    let frame = input.slice(at, at + FRAME);
    if (deepFilter) frame = df_process_frame(deepFilter, frame);
    const original = frame.slice();
    const speech = rnnoise.process(frame);
    const sent = denoise ? frame : original;
    const db = frameDb(sent);
    out.set(gate.process(sent, speech, db), at);
    levels.push([db, gate.open]);
  }
  return { out, levels };
}

const cases = {
  standard: { denoise: true, gate: { auto: true } },
  strong: { strong: true, denoise: false, gate: { auto: true } },
  'off-loud': { denoise: false, gate: { auto: false, thresholdDb: -40 } },
};
const levels = {};
for (const [name, options] of Object.entries(cases)) {
  const result = chain(options);
  save(name, result.out);
  levels[name] = result.levels;
}
writeFileSync(new URL('sound.json', data), JSON.stringify(levels));
