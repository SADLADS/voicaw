// The spelling dictionaries of today's app (npm's dictionary-en-gb and dictionary-en), copied into
// native/assets/dictionaries as the Windows build on GitHub has no npm packages. After updating them:
// node native/assets/dictionaries.mjs (vectors/spelling.mjs says when they differ).
import { copyFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const path = (at) => fileURLToPath(new URL(at, import.meta.url));

/** Per language: [the package's file, our copy] for the rules, the words and the licence. */
export const DICTIONARIES = Object.fromEntries([['en-GB', 'dictionary-en-gb'], ['en-US', 'dictionary-en']]
  .map(([language, name]) => [language, [['index.aff', 'aff'], ['index.dic', 'dic'], ['license', 'license']]
    .map(([file, ending]) => [path(`../../node_modules/${name}/${file}`), path(`dictionaries/${language}.${ending}`)])]));

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const [packaged, copy] of Object.values(DICTIONARIES).flat()) copyFileSync(packaged, copy);
}
