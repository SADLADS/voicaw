// How fast the device's search of encrypted chats is (utils/messageSearch.js), over made-up
// messages: indexing them, then scanning stored segments. `npm run bench:search` in client/.
import { createServer } from 'vite';

const vite = await createServer({ server: { middlewareMode: true, ws: false }, logLevel: 'error' });
const search = await vite.ssrLoadModule('/src/utils/messageSearch.js');

const WORDS = 'the quick brown fox jumps over lazy dog pizza tonight meeting tomorrow holiday crème brûlée naïve café привет как дела maybe later see you there'.split(' ');
let seed = 1;
const random = (n) => { seed = (seed * 48271) % 2147483647; return seed % n; };
const message = (i) => {
  const text = Array.from({ length: 4 + random(24) }, () => WORDS[random(WORDS.length)]).join(' ');
  if (i % 15 === 0) return `![photo ${i}.jpg](https://s3.example/a/${i}#v=1&k=KEYKEYKEY&t=image/jpeg) ${text}`;
  return i % 11 === 0 ? `${text} https://example.com/${i}` : text;
};
const COUNT = 50000;
const SEGMENT = 200;
const texts = Array.from({ length: COUNT }, (_, i) => message(i));
const median = (runs, fn) => {
  const times = [];
  for (let i = 0; i < runs; i += 1) { const t = performance.now(); fn(); times.push(performance.now() - t); }
  return times.sort((a, b) => a - b)[runs >> 1].toFixed(1);
};

const index = (p, i) => ({ i, s: 1 + (i % 2), t: 1.7e9 + i, p, ...search.indexMessage(p) });
console.log(`index ${COUNT} messages: ${median(5, () => texts.map(index))} ms`);
const entries = texts.map(index);
const encoder = new TextEncoder();
const segments = [];
for (let i = 0; i < COUNT; i += SEGMENT) segments.push(encoder.encode(JSON.stringify(entries.slice(i, i + SEGMENT))));

for (const [name, params] of Object.entries({
  'rare word': { content: 'nothinglikethis' }, 'common word': { content: 'pizza' }, 'phrase': { content: '"quick brown"' }, 'has:image': { has: ['image'] },
})) {
  let total;
  const ms = median(7, () => {
    total = 0;
    const match = search.messageMatcher(params);
    for (const bytes of segments) {
      total += match.scan(bytes).length;
    }
  });
  console.log(`search, ${name}: ${ms} ms (${total} found)`);
}
await vite.close();
