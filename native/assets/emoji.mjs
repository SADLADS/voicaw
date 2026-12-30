// Makes native/assets/emoji.json from what today's app has: `names`, what `:name:` in a message becomes
// (remark-emoji), `drawn`, each emoji there's a picture of, with its id, and `kinds`, all of them as the
// picker has them: { id, name, keywords, codes, looks, place (in the data, which decides what's found first) }. Run after an update of either:
// node native/assets/emoji.mjs
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import emojilib from 'emojilib';

const { aliases, categories, emojis } = createRequire(import.meta.url)('@emoji-mart/data/sets/15/twitter.json');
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
const place = new Map(Object.keys(emojis).map((id, at) => [id, at]));
const codes = (of) => [of, ...Object.entries(aliases).filter(([, id]) => id === of).map(([alias]) => alias)];
const kinds = categories.map((kind) => {
  const all = kind.emojis.map((id) => emojis[id]);
  return `${JSON.stringify(kind.id)}: [\n${all.map(({ id, name, keywords, skins }) => JSON.stringify({ id, name, keywords, codes: codes(id), looks: skins.map(({ native }) => native), place: place.get(id) })).join(',\n')}\n]`;
});
const lines = (object) => Object.entries(object).map((entry) => entry.map((it) => JSON.stringify(it)).join(': ')).join(',\n');
writeFileSync(new URL('emoji.json', import.meta.url), `{"names": {\n${lines(names)}\n}, "drawn": {\n${lines(Object.fromEntries(drawn))}\n}, "kinds": {\n${kinds.join(',\n')}\n}}\n`);
console.log(`${Object.keys(names).length} names, ${drawn.size} drawn`);
