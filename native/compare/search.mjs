// How long today's app takes to search 100,000 messages it has kept, for `how_long_a_long_history_takes`
// (client/src/chat/kept/search.rs), which has the same ones: node native/compare/search.mjs. Its decrypting and matching
// alone: in the app, reading them from the browser's database comes on top.
import { readFileSync } from 'node:fs';
import { load } from '../vectors/app.mjs';

const { indexMessage, messageMatcher } = await load(['utils/messageSearch']);
const lines = readFileSync(new URL('../../docs/decisions.md', import.meta.url), 'utf8').split('\n').filter((line) => Buffer.byteLength(line) > 20);
const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
const parts = await Promise.all(Array.from({ length: 500 }, async (_, part) => {
  const texts = Array.from({ length: 200 }, (_, at) => {
    const id = part * 200 + at + 1;
    const p = lines[id % lines.length];
    return { i: id, s: id % 2, t: id, p, ...indexMessage(p) };
  });
  const iv = crypto.getRandomValues(new Uint8Array(12));
  return { iv, data: await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, new TextEncoder().encode(JSON.stringify(texts))) };
}));
for (const words of ['e', 'encrypted ser', '"never a word"']) {
  const since = performance.now();
  const match = messageMatcher({ content: words });
  let count = 0;
  for (const { iv, data } of parts) count += match.scan(new Uint8Array(await crypto.subtle.decrypt({ name: 'AES-GCM', iv }, key, data))).length;
  console.log(`${words}: ${count} found in ${Math.round(performance.now() - since)} ms`);
}
