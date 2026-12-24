// Spellcheck, for client/src/spelling.rs: which words today's app checks, and what its checker says
// of them. Also that our copies of its dictionaries are still the same: node native/vectors/spelling.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import nspell from 'nspell';
import { DICTIONARIES } from '../assets/dictionaries.mjs';
import { load } from './app.mjs';

const { wordsIn } = await load(['spellcheck/words']);

let seed = 7;
const random = (n) => { seed = (seed * 48271) % 2147483647; return seed % n; };
const pick = (list) => list[random(list.length)];

const texts = [
  'Hello wrold', "don't o’clock café naïve rock'n'roll 'quoted' ’tis dogs' x’", 'see https://exmaple.com/pathh and www.fooo.org or me@mial.com, ok',
  '@ottoo in #genral :smiel: ok : smiel : a:b:c', 'abc123 snake_case 3rd _under_ NASA iPhone JavaScript a I McDonald', 'Sentence starts. HTTPS://EXAMPLE.com/x yes',
  'cafe\u0301 e\u0301 \u0301x', 'Привет НАТО Кто-нибудь ΣΑΣ Ίσως Οδος', 'สวัสดีครับ 日本語 안녕', '\ufffcwrold \ufffc wrold\ufffc a@\ufffc.b', 'x²yy ½half ǅungla İstanbul ß ẞa',
  '', "''", "a''b", 'one\u00a0two\ufeffthree\u0085four', 'mail:a@b.c. (www.x) www. http:// https://',
];
const parts = ['a', 'bc', 'Hi', 'NO', 'é', "'", '’', ' ', '@', '#', ':', '.', '_', '1', 'www.', 'https://', '\ufffc', 'ส', '\u0301', '-', '/'];
while (texts.length < 1500) texts.push(Array.from({ length: 2 + random(9) }, () => pick(parts)).join(''));
const found = texts.map((text) => [text, wordsIn(text).map(({ from, to }) => [from, to])]);

const checked = {};
for (const [language, files] of Object.entries(DICTIONARIES)) {
  for (const [packaged, copy] of files) {
    if (!readFileSync(packaged).equals(readFileSync(copy))) throw new Error(`${copy} isn't today's any more: run native/assets/dictionaries.mjs`);
  }
  const [rules, words] = files.map(([, copy]) => readFileSync(copy, 'utf8'));
  const speller = nspell(rules, words);
  const known = words.split('\n').slice(1).map((line) => line.split(/[/\t]/)[0]).filter(Boolean);
  // Its own words, with endings, and with letters missing, added and swapped.
  const asked = new Set(['colour', 'color', 'organise', 'organize', 'London', 'london', 'Monday', 'monday', 'alot', 'dont', "don't", 'don’t', 'o’clock', 'Привет', 'สวัสดี', 'café', 'cafe', 'lol', 'ok']);
  while (asked.size < 6000) {
    const word = pick(known);
    const at = random(word.length);
    for (const one of [word, word + pick(['s', "'s", '’s', 'ed', 'ing', 'ly', 'er', 'ness']), pick(['un', 're', 'dis', 'in']) + word,
      word.slice(0, at) + word.slice(at + 1), word.slice(0, at) + pick(['a', 'e', 't', 'z']) + word.slice(at), word.slice(0, at) + word.slice(at).split('').reverse().join('')]) {
      for (const cased of [one, one.toLowerCase(), one.slice(0, 1).toUpperCase() + one.slice(1)]) {
        // Only what's ever asked.
        if (wordsIn(cased)[0]?.word === cased) asked.add(cased);
      }
    }
  }
  const all = [...asked];
  checked[language] = { right: all.filter((word) => speller.correct(word)), wrong: all.filter((word) => !speller.correct(word)) };
}
writeFileSync(new URL('data/spelling.json', import.meta.url), `${JSON.stringify({ found, checked })}\n`);
