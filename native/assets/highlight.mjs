// How code is coloured: highlight.js's own grammars for the languages today's app knows, as highlight.js compiles them.
//   node native/assets/highlight.mjs    writes highlight.txt, which client/src/highlight reads
//
// A line for each language: its names, a tab, and its grammar. Regular expressions, keywords and modes refer to each
// other by their number. A mode's fields are as highlight.js has them, with short names; one that's not there is off.
import { writeFileSync } from 'node:fs';
import hljs from '../../node_modules/highlight.js/lib/core.js';
import { common } from '../../node_modules/lowlight/index.js';

const source = (re) => (re instanceof RegExp ? re.source : re);

// What grammars do in code of their own. Anything else has to be written in Rust first.
const CALLBACKS = [
  ['keep', /_beginMatch = m\[1\]/],
  ['kept', /_beginMatch !== m\[1\]/],
  ['start', /m\.index !== 0/],
  ['tag', /afterMatchIndex/],
  ['dot', /before === "\."/],
];
function callback(own) {
  if (!own) return undefined;
  const known = CALLBACKS.find(([, re]) => re.test(own.toString()));
  if (!known) throw new Error(`Not known: ${own}`);
  return known[0];
}

function exported(name) {
  // What it compiles is what it was given.
  const language = hljs.getLanguage(name);
  hljs.highlight('', { language: name });
  const [regexes, keywords, modes] = [[], [], []];
  const numbers = new Map();
  const number = (list, key, value) => {
    if (!numbers.has(key)) {
      numbers.set(key, list.length);
      list.push(value);
    }
    return numbers.get(key);
  };
  const regex = (re) => number(regexes, `re ${source(re)}`, source(re));
  const called = (scope) => language.classNameAliases[scope] || scope;
  const scopes = (scope) => {
    if (!scope) return undefined;
    if (scope._wrap) return called(scope._wrap);
    return Object.keys(scope._emit).map((group) => [Number(group), called(scope[group]) ?? '']);
  };
  const mode = (it) => {
    if (numbers.has(it)) return numbers.get(it);
    const at = modes.length;
    numbers.set(it, at);
    modes.push(null);
    const words = it.keywords && Object.entries(it.keywords).map(([word, [kind, score]]) => [word, called(kind), score]);
    if (it.contains.length !== it.matcher.count) throw new Error(`${name}: not all of a mode's rules`);
    const flag = (value) => (value ? true : undefined);
    const on = [callback(it.__beforeBegin), callback(it['on:begin'])].filter(Boolean);
    modes[at] = {
      scope: typeof it.scope === 'string' ? called(it.scope) : undefined,
      begin: scopes(it.beginScope),
      end: scopes(it.endScope),
      rules: it.contains.map((inside) => [regex(inside.begin), mode(inside)]),
      stop: it.terminatorEnd ? regex(it.terminatorEnd) : undefined,
      illegal: it.illegal ? regex(it.illegal) : undefined,
      ends: it.endRe ? regex(it.endRe) : undefined,
      words: words && number(keywords, `words ${JSON.stringify(words)}`, words),
      word: words && regex(it.keywordPatternRe),
      starts: it.starts ? mode(it.starts) : undefined,
      sub: it.subLanguage == null ? undefined : [it.subLanguage].flat(),
      auto: flag(Array.isArray(it.subLanguage)),
      on: on.length ? on : undefined,
      off: callback(it['on:end']),
      relevance: it.relevance === 1 ? undefined : it.relevance,
      skip: flag(it.skip),
      exclude_begin: flag(it.excludeBegin),
      exclude_end: flag(it.excludeEnd),
      return_begin: flag(it.returnBegin),
      return_end: flag(it.returnEnd),
      ends_parent: flag(it.endsParent),
      ends_with_parent: flag(it.endsWithParent),
    };
    return at;
  };
  mode(language);
  return {
    any_case: Boolean(language.case_insensitive), unicode: Boolean(language.unicodeRegex), no_auto: Boolean(language.disableAutodetect),
    superset: language.supersetOf, regexes, keywords, modes,
  };
}

for (const [name, language] of Object.entries(common)) hljs.registerLanguage(name, language);
const lines = Object.keys(common).map((name) => {
  const names = [name, ...(hljs.getLanguage(name).aliases ?? [])].map((it) => it.toLowerCase());
  return `${names.join(' ')}\t${JSON.stringify(exported(name))}`;
});
writeFileSync(new URL('highlight.txt', import.meta.url), `${lines.join('\n')}\n`);
console.log(`${lines.length} languages, ${lines.join('\n').length} characters; the longest is ${Math.max(...lines.map((it) => it.length))}`);
