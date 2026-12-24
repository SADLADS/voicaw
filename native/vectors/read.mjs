// Runs today's app on a file of cases (as data/crypto.json, or made by Rust) and says which answers
// differ: node native/vectors/read.mjs [file.json, data/crypto.json by default]
import { isDeepStrictEqual } from 'node:util';
import { readFileSync } from 'node:fs';
import { answer } from './formats.mjs';

const { cases } = JSON.parse(readFileSync(process.argv[2] ?? new URL('data/crypto.json', import.meta.url), 'utf8'));
if (!cases?.length) throw new Error('No cases');
let wrong = 0;
for (const { name, open, input, ...expected } of cases) {
  const got = await answer({ open, input });
  if (isDeepStrictEqual(got, expected)) continue;
  wrong++;
  console.error(`${name} (${open}): expected ${JSON.stringify(expected).slice(0, 300)}, today's app says ${JSON.stringify(got).slice(0, 300)}`);
}
console.log(`${cases.length - wrong} of ${cases.length} agree`);
process.exitCode = wrong ? 1 : 0;
