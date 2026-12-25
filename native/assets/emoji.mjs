// Makes native/assets/emoji.json from what today's app has: `names`, what `:name:` in a message becomes
// (remark-emoji), and `drawn`, each emoji there's a picture of, with its id. Run after an update of either:
// node native/assets/emoji.mjs
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import emojilib from 'emojilib';

const { emojis } = createRequire(import.meta.url)('@emoji-mart/data/sets/15/twitter.json');
const names = Object.fromEntries(Object.entries(emojilib.lib).map(([name, { char }]) => [name, char]));
// As emoji/emojiIndex.js: also without the variation selector, which keyboards often leave out.
const drawn = new Map();
for (const { id, skins } of Object.values(emojis)) {
  for (const { native } of skins) {
    drawn.set(native, id);
    const bare = native.replace(/\ufe0f/g, '');
    if (!drawn.has(bare)) drawn.set(bare, id);
  }
}
const lines = (object) => Object.entries(object).map((entry) => entry.map((it) => JSON.stringify(it)).join(': ')).join(',\n');
writeFileSync(new URL('emoji.json', import.meta.url), `{"names": {\n${lines(names)}\n}, "drawn": {\n${lines(Object.fromEntries(drawn))}\n}}\n`);
console.log(`${Object.keys(names).length} names, ${drawn.size} drawn`);
