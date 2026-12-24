// What JavaScript says for client/src/i18n.rs's test: node native/vectors/i18n.mjs
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { createInstance } from 'i18next';

const folder = new URL('../../client/src/i18n/', import.meta.url);
const languages = ['en-GB', 'ru', 'ja', 'th'];
const strings = Object.fromEntries(languages.map((code) => [code, {
  translation: Object.assign({}, ...readdirSync(new URL(`${code}/`, folder))
    .map((name) => JSON.parse(readFileSync(new URL(`${code}/${name}`, folder), 'utf8')))),
}]));
const flat = (node, prefix = '') => Object.entries(node)
  .flatMap(([key, value]) => (typeof value === 'string' ? [prefix + key] : flat(value, `${prefix}${key}.`)));
const keys = flat(strings['en-GB'].translation);
const plurals = keys.filter((key) => key.endsWith('_other')).map((key) => key.slice(0, -'_other'.length));
const single = keys.filter((key) => !/_(one|other)$/.test(key));
const every = (list, n) => list.filter((_, i) => i % n === 0);
const name = "Zoë <b> & 'Ann'";

const out = {};
for (const lng of languages) {
  const i18n = createInstance();
  i18n.init({ lng, fallbackLng: 'en-GB', resources: strings, initAsync: false, interpolation: { escapeValue: false } });
  const rules = new Intl.PluralRules(lng);
  out[lng] = {
    plurals: [...Array(130).keys(), 1000, 1001, 1002, 1011, 1000000].map((n) => [n, rules.select(n)]),
    texts: [
      ...every(plurals, 6).flatMap((key) => [0, 1, 3, 11, 21].map((count) => ({ key, count, name, text: i18n.t(key, { count, name }) }))),
      ...every(single, 25).map((key) => ({ key, name, text: i18n.t(key, { name }) })),
    ],
  };
}
writeFileSync(new URL('data/i18n.json', import.meta.url), `${JSON.stringify(out)}\n`);
