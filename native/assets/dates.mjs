// How every language writes dates and times, out of the same tables Chrome has (Intl, from Unicode's CLDR):
//   node native/assets/dates.mjs    writes dates.txt, which client/src/dates reads
//
// The first part is every different piece of text once, a line each. Then a line for each language: its tag and which
// pieces it takes, in the order `PIECES` has them. One that's written as its language without a country is left out.
import { writeFileSync } from 'node:fs';

const UTC = { timeZone: 'UTC' };
const at = (month, day, hour = 12, minute = 0) => Date.UTC(2026, month, day, hour, minute, 5);
const list = (count, make) => Array.from({ length: count }, (_, index) => make(index));
const clean = (text) => {
  if (/[\n\t|{}]/.test(text)) throw new Error(`Can't be written: ${JSON.stringify(text)}`);
  return text;
};

// Chrome writes whole dates with plain spaces where the tables have narrow ones.
const plain = (text) => text.replaceAll('\u202f', ' ');

const made = new Map();
function formatter(locale, options) {
  const key = `${locale} ${JSON.stringify(options)}`;
  if (!made.has(key)) made.set(key, new Intl.DateTimeFormat(locale, { ...options, ...UTC }));
  return made.get(key);
}

// A pattern: what's written, with {d} for a day, {dd} for one of two digits, and so on.
function pattern(locale, options) {
  const format = formatter(locale, options);
  const parts = format.formatToParts(at(3, 24, 4));
  const digits = digitsOf(locale);
  const two = (type, when) => {
    const part = format.formatToParts(when).find((it) => it.type === type);
    return [...part.value].length > 1;
  };
  // In every calendar one of these is a month, or a day, of one digit.
  const always = (type) => list(12, (month) => list(28, (day) => at(month, day + 1))).flat().every((when) => two(type, when));
  return parts.map(({ type, value }) => {
    const isNumber = [...value].every((it) => digits.includes(it));
    switch (type) {
      case 'day': return always('day') ? '{dd}' : '{d}';
      case 'month':
        if (!isNumber && options.month !== 'long') throw new Error(`${locale}: a month that's no number`);
        return isNumber ? (always('month') ? '{mm}' : '{m}') : '{month}';
      case 'year': return '{y}';
      case 'hour': return '{h}';
      case 'minute': return '{min}';
      case 'second': return '{s}';
      case 'dayPeriod': return '{half}';
      // Of a calendar that names it: every date anybody sees is in the same one.
      case 'era': case 'literal': return clean(plain(value));
      default: throw new Error(`${locale}: a ${type}`);
    }
  }).join('');
}

const digitsOf = (locale) => [...new Intl.NumberFormat(locale, { useGrouping: false }).format(9876543210)].reverse().join('');
const partOf = (locale, options, type, when) =>
  clean(plain(formatter(locale, options).formatToParts(when).find((it) => it.type === type)?.value ?? ''));

// The names of the calendar's own months, from its first.
function months(locale, options) {
  const isAlone = Object.keys(options).length === 1;
  const { calendar } = formatter(locale, {}).resolvedOptions();
  const inNumbers = formatter(`en-u-ca-${calendar}-nu-latn`, { month: 'numeric' });
  const names = [];
  for (let day = 0; day < 366; day += 1) {
    const when = Date.UTC(2026, 0, 1 + day);
    const number = Number(inNumbers.formatToParts(when).find((it) => it.type === 'month').value);
    // By itself it's all that's written: 9月, where a date has 月 beside the month.
    names[number - 1] ??= isAlone ? clean(plain(formatter(locale, options).format(when))) : partOf(locale, options, 'month', when);
  }
  if (names.length !== 12) throw new Error(`${locale}: ${names.length} months`);
  return names.join('|');
}

const DATE = {};
const LONG = { day: 'numeric', month: 'long', year: 'numeric' };
const DAY_MONTH = { day: 'numeric', month: 'long' };
const MONTH_YEAR = { month: 'long', year: 'numeric' };
const TIME = { hour: 'numeric', minute: '2-digit' };
const TIMES = [TIME, { ...TIME, hour12: true }, { ...TIME, hourCycle: 'h23', hour: '2-digit' }];
const UNITS = ['minute', 'hour', 'day', 'month', 'year'];
const CATEGORIES = ['zero', 'one', 'two', 'few', 'many', 'other'];

const time = (options) => [
  (locale) => pattern(locale, options),
  (locale) => pattern(locale, { ...options, second: '2-digit' }),
  (locale) => list(24, (hour) => partOf(locale, options, 'hour', at(3, 24, hour, 30))).join('|'),
  (locale) => list(24, (hour) => partOf(locale, options, 'dayPeriod', at(3, 24, hour, 30))).join('|'),
];

// How it says how far off something is, for each kind of number (`kinds`): before now, then after.
function relative(locale, unit, sign) {
  const kinds = new Intl.PluralRules(locale);
  const format = new Intl.RelativeTimeFormat(locale, { numeric: 'always' });
  return CATEGORIES.map((category) => {
    const number = list(199, (n) => n + 1).find((n) => kinds.select(n) === category);
    if (!number) return '';
    const parts = format.formatToParts(sign * number, unit);
    return parts.map((it) => (it.type === 'literal' ? clean(it.value) : '{n}')).join('');
  }).join('|');
}

// Yesterday, and the day before: empty where that's as any other day.
function pastDays(locale) {
  const [words, numbers] = ['auto', 'always'].map((numeric) => new Intl.RelativeTimeFormat(locale, { numeric }));
  return [1, 2].map((day) => words.format(-day, 'day')).map((word, index) => (word === numbers.format(-1 - index, 'day') ? '' : clean(word))).join('|');
}

const PIECES = [
  digitsOf,
  (locale) => new Intl.DateTimeFormat(locale).resolvedOptions().calendar,
  (locale) => pattern(locale, DATE),
  (locale) => pattern(locale, LONG),
  (locale) => pattern(locale, DAY_MONTH),
  (locale) => pattern(locale, MONTH_YEAR),
  ...[LONG, DAY_MONTH, MONTH_YEAR, { month: 'long' }].map((options) => (locale) => months(locale, options)),
  ...['long', 'short'].map((weekday) => (locale) => list(7, (day) => partOf(locale, { weekday }, 'weekday', at(10, 1 + day))).join('|')),
  ...TIMES.flatMap(time),
  // Which kind of number each of 0 to 199 is, and how large ones are written.
  (locale) => list(200, (n) => CATEGORIES.indexOf(new Intl.PluralRules(locale).select(n))).join(''),
  (locale) => [1234, 123456].map((n) => new Intl.RelativeTimeFormat(locale).formatToParts(n, 'year').filter((it) => it.unit)
    .map((it) => (it.type === 'group' ? it.value : '0'.repeat([...it.value].length))).join('')).join('|'),
  ...UNITS.flatMap((unit) => [-1, 1].map((sign) => (locale) => relative(locale, unit, sign))),
  pastDays,
];

const letters = [...'abcdefghijklmnopqrstuvwxyz'];
const pairs = letters.flatMap((a) => letters.map((b) => a + b));
const names = (type, codes) => {
  const known = new Intl.DisplayNames('en', { type, fallback: 'none' });
  return codes.filter((code) => known.of(code));
};
const canonical = (tag) => Intl.getCanonicalLocales(tag)[0] === tag;
const supported = (tag) => Intl.DateTimeFormat.supportedLocalesOf(tag).length > 0;
const languages = names('language', [...pairs, ...pairs.flatMap((pair) => letters.map((c) => pair + c))])
  .filter((tag) => canonical(tag) && supported(tag));
const countries = names('region', pairs.map((pair) => pair.toUpperCase())).filter((code) => canonical(`en-${code}`));
const SCRIPTS = ['Latn', 'Cyrl', 'Arab', 'Deva', 'Hans', 'Hant', 'Beng', 'Guru'];

const known = new Map();
const number = (piece) => {
  if (!known.has(piece)) known.set(piece, known.size);
  return known.get(piece);
};
const written = [];
for (const language of languages) {
  const own = (tag) => PIECES.map((piece) => piece(tag));
  const usual = own(language);
  const hours = new Intl.DateTimeFormat(language, TIME).resolvedOptions().hourCycle;
  written.push([language, usual]);
  made.clear();
  const same = (a, b) => a.every((piece, index) => piece === b[index]);
  for (const tag of [...countries.map((it) => `${language}-${it}`), ...SCRIPTS.map((it) => `${language}-${it}`)]) {
    // Asking for a country there's no table for gives the language's, but maybe in the country's calendar or hours.
    const { locale, calendar, hourCycle } = new Intl.DateTimeFormat(tag, TIME).resolvedOptions();
    if (locale !== tag && calendar === usual[1] && hourCycle === hours) continue;
    const pieces = own(tag);
    if (!same(pieces, usual)) written.push([tag, pieces]);
  }
}
written.sort(([a], [b]) => (a < b ? -1 : 1));
const lines = written.map(([tag, pieces]) => `${tag} ${pieces.map(number).join(' ')}`);
const text = `${[...known.keys()].join('\n')}\n\n${lines.join('\n')}\n`;
writeFileSync(new URL('dates.txt', import.meta.url), text);
console.log(`${languages.length} languages, ${written.length} ways, ${known.size} pieces, ${text.length} characters`);
