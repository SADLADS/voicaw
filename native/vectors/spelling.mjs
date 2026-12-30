// Spellcheck, for client/src/spelling.rs: which words today's app checks, and what its checker says
// of them. Also that our copies of its dictionaries are still the same: node native/vectors/spelling.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import nspell from 'nspell';
import { DICTIONARIES } from '../assets/dictionaries.mjs';
import { load } from './app.mjs';

const { wordsIn, rankSuggestions } = await load(['spellcheck/words', 'spellcheck/rankSuggestions']);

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

// How corrections are put in order, and the first one of common mistakes.
const british = nspell(...DICTIONARIES['en-GB'].map(([, copy]) => readFileSync(copy, 'utf8')));
// Each with what was meant.
const meant = Object.fromEntries(`wrold:world teh:the recieve:receive seperate:separate definately:definitely occured:occurred untill:until tommorow:tomorrow alot:allot freind:friend beleive:believe wierd:weird goverment:government adress:address begining:beginning calender:calendar
 collegue:colleague comming:coming commitee:committee concious:conscious dissapear:disappear embarass:embarrass enviroment:environment existance:existence familar:familiar finaly:finally foriegn:foreign grammer:grammar harrass:harass immediatly:immediately independant:independent
 knowlege:knowledge liason:liaison libary:library lisence:licence maintainance:maintenance neccessary:necessary noticable:noticeable occassion:occasion paralel:parallel persue:pursue posession:possession prefered:preferred privelege:privilege probaly:probably publically:publicly
 reccomend:recommend refered:referred relevent:relevant religous:religious remeber:remember resistence:resistance sieze:seize succesful:successful suprise:surprise tendancy:tendency therefor:therefore threshhold:threshold truely:truly unforseen:unforeseen
 whereever:wherever writting:writing mesage:message misspeled:misspelled secnd:second Thsi:This Amercia:America langauge:language becuase:because wich:which peopel:people shoud:should thier:their`.split(/\s+/).map((one) => one.split(':')));
const mistakes = Object.keys(meant);
const ranked = mistakes.map((word) => { const some = british.suggest(word); return [word, some, rankSuggestions(word, some)]; });
for (let n = 0; n < 200; n += 1) {
  const word = pick(mistakes);
  const some = Array.from({ length: 2 + random(8) }, () => { const one = pick(mistakes); const at = random(3); return random(2) ? word.slice(0, at) + pick(['a', 'E', 'é', '']) + word.slice(at + random(2)) : one; });
  ranked.push([word, some, rankSuggestions(word, some)]);
}
const offered = mistakes.filter((word) => !british.correct(word)).map((word) => [word, meant[word], rankSuggestions(word, british.suggest(word)).slice(0, 5)]);
writeFileSync(new URL('data/spelling.json', import.meta.url), `${JSON.stringify({ found, checked, ranked, offered })}\n`);
