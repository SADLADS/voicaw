// What today's message box makes of text, for client/src/editor: node native/vectors/editor.mjs
import { writeFileSync } from 'node:fs';
import { EditorState, TextSelection } from 'prosemirror-state';
import { load } from './app.mjs';

const { markdownPreview, textToDoc, docToText, deleteWord, textBeforeCaret } = await load(['editor/messageDoc', 'editor/markdownPreview']);
const options = {
  resolveCustomEmoji: () => 'x',
  resolveMention: (id) => ({ 7: 'Ann', 12: 'Bob Smith' })[id],
  resolveRole: (id) => ({ 3: { name: 'Admins', color: '#ff8800' }, 4: { name: 'Plain', color: null } })[id],
  resolveChannel: (id) => ({ 5: { name: 'general' } })[id],
};

const messages = [
  '', 'Hello', 'One\n\nTwo\n', 'Hi <@7>, <@12>!', '<@99> <@&99> <#99>', '<@&3> <@&4> <#5>', '<@7><@7>', '<:cat:12><:cat:12> <:a b:1>',
  '![a.png](attachment:3) and ![b\\]\\_c.pdf](attachment:14)', '![old\\*.png](https://files.example/x.bin#v=2&k=a_b-c) kept',
  '![odd name\\\\](attachment:0)', '![](attachment:5)', '![x](attachment:x)', '![x](ftp://a/b)', '![x](https://a b)',
  '<t:1766534400> <t:1766534400:R> <t:-5:f> <t:007:t>', '<t:9999999999999> <t:8640000000001> <t:8640000000000> <t:1:x> <t:12345678901234>',
  '![not\nan](attachment:1)', '`<@7>`', '\\<@7>', 'e\u0301 👨‍👩‍👧 สวัสดี <@7> 日本', '<<@7>>', '![a](attachment:1)![b](attachment:2)',
];
const objects = (doc) => {
  const found = [];
  doc.descendants((node) => { if (node.isInline && !node.isText) found.push({ type: node.type.name, ...node.attrs }); });
  return found;
};
const documents = messages.map((message) => {
  const doc = textToDoc(message, options);
  return { message, text: doc.textBetween(0, doc.content.size, '\n', () => '￼'), objects: objects(doc), back: docToText(doc) };
});

const deletions = [];
for (const text of ['one two', 'one  two  ', 'it’s_1 don\'t.', 'a+b==c', '  ', 'x <@7>', 'x<@7>y', '<@7> ', 'สวัสดีครับ เพื่อน', '日本語です。', 'e\u0301te\u0301 naïve', '!?x', 'one\ntwo']) {
  for (const [direction, name] of [[-1, 'back'], [1, 'forward']]) {
    const doc = textToDoc(text, options);
    doc.forEach((line, offset) => {
      for (let at = 0; at <= line.content.size; at++) {
        const caret = offset + 1 + at;
        const before = line.textBetween(0, at, undefined, () => '￼');
        if (/[\ud800-\udbff]$/.test(before)) continue; // Inside a character.
        let state = EditorState.create({ doc, selection: TextSelection.create(doc, caret) });
        const beforeCaret = textBeforeCaret(state);
        const place = doc.textBetween(0, caret, '\n', () => '￼');
        const did = deleteWord(direction)(state, (tr) => { state = state.apply(tr); });
        if (did) deletions.push({ text, direction: name, before: place, beforeCaret, left: docToText(state.doc), leftBefore: state.doc.textBetween(0, state.selection.from, '\n', () => '￼') });
      }
    });
  }
}

const shown = [
  '**bold** and *it* _too_ __under__ ~~gone~~ ||secret||', '***both***', '**bold *in* it**', '*it **bold** it*', '***a** b*', '***a* b**',
  '** no** **no ** * a* a * b', 'snake_case_name _a_b _a_', '__a__b __a__', '|| spaced ||', '||||', '****', '**', '*', '**a', 'a**b**c',
  '\\*not\\* *a\\*b*', '`code **x**` **`a**`b**', '``a`b`` `', '`a``b`', '```', '``` x', '> quote **b**', '>no', '> ', '# head', '-# small',
  '```on one line```', '   ```js', '    ```js', '```a`b```', '```\ncode **x**\n```', '```js\nlet a;```\n**after**', '```\nopen\n\n> still', '```\n```\nafter',
  '```\ncode ``` \nx', '```\n````\nx', '**日本**語 _ไทย_ *🎉* **é**', '*สวัสดี*ี _ก_ั', '|| `a||b` ||', '~~a~~~', '~~~a~~~', '*a**b*', '**a*b**', '*a* *b* **c** __d__',
  '\u00a0*a\u00a0* *\u00a0a*', '_a_\u0301', '**a\\**', '*a`*`*', '`` ` ``', '￼ **￼**', 'x'.repeat(50) + ' *y*', '> *a* `b` ||c||', '```\n\n```', '\t```x', '**_~~all~~_**',
];
// Everything short made of markers and letters, to find corners nobody thinks of.
const alphabet = ['*', '**', '_', '__', '`', '|', '||', '~~', 'a', ' ', '\\', '\n', '```', 'é'];
let seed = 7;
const random = (n) => { seed = (seed * 1103515245 + 12345) % 2147483648; return Math.floor((seed / 2147483648) * n); };
while (shown.length < 3000) shown.push(Array.from({ length: 2 + random(11) }, () => alphabet[random(alphabet.length)]).join(''));
const previews = shown.map((text) => ({ text, lines: markdownPreview(text.split('\n')).map(({ block, spans }) => [block, ...spans.filter((s) => s.to > s.from).map((s) => [s.from, s.to, s.className])]) }));

writeFileSync(new URL('data/editor.json', import.meta.url), `${JSON.stringify({ documents, deletions, previews })}\n`);
