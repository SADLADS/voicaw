// Code as today's app colours it, for client/src/highlight: node native/vectors/highlight.mjs
// With a file to write to, and files of code after it, of those instead (a wider look than is kept here).
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { common, createLowlight } from '../../node_modules/lowlight/index.js';

const lowlight = createLowlight(common);
const paths = new Map();
function coloured(language, code) {
  const runs = [];
  const walk = (node, scopes) => {
    if (node.type === 'text') {
      const path = scopes.join(' ');
      if (!paths.has(path)) paths.set(path, paths.size);
      const at = paths.get(path);
      const count = [...node.value].length;
      if (runs.length && runs.at(-1)[1] === at) runs.at(-1)[0] += count;
      else runs.push([count, at]);
      return;
    }
    const names = node.properties?.className ?? [];
    const own = names[0]?.startsWith('hljs-') ? [[names[0].slice(5), ...names.slice(1).map((it) => it.replace(/_+$/, ''))].join('.')] : [];
    node.children.forEach((child) => walk(child, [...scopes, ...own]));
  };
  try {
    walk(lowlight.highlight(language, `${code}\n`), []);
  } catch {
    return null;
  }
  return runs;
}

let seed = 11;
const next = (below) => { seed = (seed * 48271) % 2147483647; return seed % below; };
const one = (list) => list[next(list.length)];
const SIGNS = [...'(){}[]<>;:,.=+-*/%!?&|^~@#$\\\'"`_'];
const THINGS = ['"text"', "'t'", '`a ${b} c`', '// note', '/* note */', '# note', '-- note', '<!-- x -->', '<div class="a">', '</div>', '<br/>', '<T, A>', '0x1F', '12.5e3', '1_000',
  'name', 'Name', 'NAME', 'x', 'a.b', 'f(x)', '=>', '->', '::', '===', '&&', '...', '<?php', '?>', '<style>a { b: c }</style>', '<script>let a = 1;</script>', '{{ x }}', '%{a}', '@media', '#fff', '$var', '${x}', '@name', ':sym',
  '```', '**b**', '- item', '1. item', '> quote', '[a](b)', 'key: value', '"key": 1', '[section]', 'a = 1', '>>> x', '$ ls', '+added', '-gone', '@@ -1,2 +3,4 @@', '&amp;', '\\n', 'r"a"', 'f"{x}"', '"""doc"""', '/re+/g', '<<EOF', 'EOF', 'привет', 'ไทย', '🎉', '\t'];
function soup(language) {
  const grammar = readFileSync(new URL('../assets/highlight.txt', import.meta.url), 'utf8').split('\n').find((it) => it.startsWith(`${language}\t`) || it.startsWith(`${language} `));
  const { keywords } = JSON.parse(grammar.slice(grammar.indexOf('\t')));
  const words = keywords.flat().map(([word]) => word);
  return () => Array.from({ length: 12 + next(30) }, () => {
    const kind = next(10);
    const piece = kind < 4 && words.length ? one(words) : kind < 7 ? one(THINGS) : one(SIGNS);
    return piece + one(['', ' ', ' ', ' ', '\n', '\n  ']);
  }).join('');
}

const LANGUAGES = { js: 'js', mjs: 'js', jsx: 'jsx', ts: 'ts', css: 'css', scss: 'scss', less: 'less', json: 'json', md: 'md', py: 'py', sh: 'bash', yml: 'yaml', yaml: 'yaml', html: 'html', xml: 'xml', rs: 'rust', c: 'c', h: 'cpp',
  cpp: 'cpp', java: 'java', kt: 'kotlin', go: 'go', rb: 'ruby', php: 'php', sql: 'sql', lua: 'lua', pl: 'perl', pm: 'perl', r: 'r', swift: 'swift', m: 'objectivec', cs: 'csharp', diff: 'diff', patch: 'diff', toml: 'toml', ini: 'ini', wat: 'wasm', graphql: 'graphql', vb: 'vb', mk: 'makefile' };
const [output, ...files] = process.argv.slice(2);
const cases = [];
const add = (language, code) => cases.push([language, code, coloured(language, code)]);
if (output) {
  for (const file of files) {
    // As much as a long message has.
    const text = readFileSync(file, 'utf8').replaceAll('\r', '');
    const from = next(Math.max(1, text.length - 4000));
    add(LANGUAGES[file.split('.').pop()], text.slice(from, from + 4000).toWellFormed());
  }
} else {
  for (const language of Object.keys(common)) {
    const make = soup(language);
    for (let count = 0; count < 40; count += 1) add(language, make());
  }
  const root = new URL('../../', import.meta.url);
  for (const [language, file] of [['jsx', 'client/src/components/CodeBlock.jsx'], ['js', 'client/src/utils/dateFormat.js'], ['css', 'client/src/assets/css/hljs-light.css'], ['rust', 'native/client/src/emoji.rs'],
    ['python', 'native/assets/fonts.py'], ['bash', 'native/check.sh'], ['yaml', '.github/workflows/native-windows.yml'], ['json', 'client/package.json'], ['toml', 'native/Cargo.toml']]) {
    add(language, readFileSync(fileURLToPath(new URL(file, root)), 'utf8').slice(0, 4000));
  }
  add('nothing-known', 'let a = 1');
}
writeFileSync(output ?? new URL('data/highlight.json', import.meta.url), `${JSON.stringify({ paths: [...paths.keys()], cases })}\n`);
console.log(`${cases.length} pieces of code`);
