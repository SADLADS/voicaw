// What today's app makes of messages' markdown, for client/src/formatted: node native/vectors/formatted.mjs
import { writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import ReactMarkdown, { defaultUrlTransform } from 'react-markdown';
import remarkGfm from 'remark-gfm';
import remarkEmoji from 'remark-emoji';
import { load } from './app.mjs';

const app = await load(['utils/remarkDiscord', 'utils/rehypeHighlightShared', 'utils/rehypeTightLists', 'utils/rehypeMentions',
  'emoji/rehypeTwemoji', 'emoji/emojiIndex', 'utils/attachmentMarkup']);
const index = app.buildEmojiIndex(createRequire(import.meta.url)('@emoji-mart/data/sets/15/twitter.json'));
// As MessageList.jsx has them.
const options = {
  remarkPlugins: [remarkGfm, app.remarkDiscord, remarkEmoji],
  rehypePlugins: [app.rehypeHighlightShared, app.rehypeTightLists, app.rehypeMentions, app.rehypeTwemoji(index, 'https://s3')],
  urlTransform: (url) => (app.placeholderIdFromUrl(url) !== null ? url : defaultUrlTransform(url)),
};

const STYLES = { strong: 'b', em: 'i', del: 's', u: 'u', code: 'c' };
const BLOCKS = new Set(['p', 'h1', 'h2', 'h3', 'ul', 'ol', 'blockquote', 'pre']);
const list = (children) => [children ?? []].flat(Infinity).filter((child) => child != null && child !== '');
const textOf = (node) => (typeof node === 'string' ? node : list(node.props.children).map(textOf).join(''));

// Pieces of a line: [what, styles, link, spoiler's number].
function inline(nodes, state) {
  const out = [];
  const add = (what, { styles, link, spoiler }) => {
    const last = out.at(-1);
    const rest = [[...styles].sort().join(''), link ?? null, spoiler ?? null];
    if (what.text !== undefined && last?.[0].text !== undefined && JSON.stringify(last.slice(1)) === JSON.stringify(rest)) last[0].text += what.text;
    else out.push([what, ...rest]);
  };
  const walk = (node, how) => {
    if (typeof node === 'string') return add({ text: node }, how);
    const { type, props } = node;
    const inside = (more) => list(props.children).forEach((child) => walk(child, { ...how, ...more }));
    if (type === 'br') return add({ text: '\n' }, how);
    if (STYLES[type]) return inside({ styles: new Set([...how.styles, STYLES[type]]) });
    if (type === 'a') return inside({ link: [props.href, props.title ?? null] });
    if (type === 'img') {
      if (props['data-custom-emoji'] != null) return add({ custom: [props['data-custom-emoji'], props.src.split('/').pop()] }, how);
      if (props.className === 'emoji') return add({ emoji: [props.alt, props.title.slice(1, -1)] }, how);
      return add({ picture: [props.src, props.alt ?? ''] }, how);
    }
    if (type !== 'span') throw new Error(`What's a ${type}?`);
    if (props.className === 'spoiler') return inside({ spoiler: how.spoiler ?? ++state.spoilers });
    if (props['data-mention-id']) return add({ person: props['data-mention-id'] }, how);
    if (props['data-role-mention-id']) return add({ role: props['data-role-mention-id'] }, how);
    if (props['data-channel-mention-id']) return add({ channel: props['data-channel-mention-id'] }, how);
    if (props['data-mention-everyone']) return add({ everyone: props['data-mention-everyone'] }, how);
    if (props['data-timestamp'] != null) return add({ time: [props['data-timestamp'], props['data-timestamp-style']] }, how);
    throw new Error(`What's ${JSON.stringify(props)}?`);
  };
  nodes.forEach((node) => walk(node, { styles: new Set(), link: null, spoiler: null }));
  return out;
}

function blocks(nodes, state, keepsLines = false) {
  const out = [];
  let loose = [];
  const flush = () => {
    // Text of no block of its own: outside lists its line breaks aren't kept.
    const line = inline(loose, state);
    if (!keepsLines) line.forEach(([what]) => { if (what.text) what.text = what.text.replace(/[ \t\n]+/g, ' '); });
    // A line break the page's own code puts before and after such text isn't kept: nobody typed it.
    if (line[0]?.[0].text) line[0][0].text = line[0][0].text.trimStart();
    if (line.at(-1)?.[0].text) line.at(-1)[0].text = line.at(-1)[0].text.trimEnd();
    if (line.some(([what]) => what.text === undefined || what.text.trim())) out.push({ p: line });
    loose = [];
  };
  for (const node of nodes) {
    if (!BLOCKS.has(node.type)) { loose.push(node); continue; }
    flush();
    const inside = list(node.props.children);
    if (node.type === 'p') out.push(node.props.className === 'blank-line' ? 'blank' : { p: inline(inside, state) });
    else if (/^h\d$/.test(node.type)) out.push({ [node.type]: inline(inside, state) });
    else if (node.type === 'blockquote') out.push({ quote: blocks(inside, state) });
    else if (node.type === 'pre') {
      const language = /(?:^| )language-(\S+)/.exec(inside[0].props.className ?? '')?.[1] ?? null;
      out.push({ code: [language, textOf(inside[0]).replace(/\n$/, '')] });
    } else {
      const items = inside.filter((item) => item.type === 'li').map((item) => blocks(list(item.props.children), state, true));
      out.push({ list: [node.type === 'ol' ? node.props.start ?? 1 : null, items] });
    }
  }
  flush();
  return out;
}

const formatted = (text) => {
  const drawn = ReactMarkdown({ children: text, ...options });
  return blocks(list(drawn.props.children), { spoilers: 0 });
};

const texts = [
  'Hello', '**bold** and *it* _too_ __under__ ~~gone~~ ||secret||', '***both*** **a *b* c** __**x**__ ~one~ ~~~', 'a\nb  \nc\\\nd', 'a\n\nb\n\n\n\nc\n',
  '# One\n## Two\n### Three\n#### Four\n##### Five **b**\n#no\n# ', 'Under\n===\nUnder\n---\n---\n***', '> quote\nlazy\n>\n> > deep\n\nafter', '> a\n>\n>\n> b\n>> c',
  '- a\n- b\n  - c\n    1. d\n- e\n\n  f\n+ g\n* h', '5. five\n6. six\n\n8) eight', '1. a\n\n   ```js\n   let a;\n   ```\n2. b', '-', '- [ ] todo\n- [x] done', '- \n- b',
  '`a` `` b`c `` `d\ne`', '```js\nlet a = 1;\n```', '```\n\n x\n\n```\nafter', '```one line```', 'a ```mid``` b', 'a ```x\ny``` b', '```js\na```', '```js b c\na\n```\n\n```', '> ```a\n> b```\n> ```\n> c\n> ```',
  '    indented', '\ttab', '| a | b |\n|---|---|\n| c | d |', 'x[^1]\n\n[^1]: note', '[a]: https://x.y\n\n[a]', '[a](https://x.y "title") [b](javascript:alert(1)) [c](/x) [d](<a b>) [**e** f](http://x.y/é?q=ü%20%zz)',
  'https://example.com/a_b_c?x=(1)&y=2), www.example.com. http://x https://a_b.c/d ftp://x.y HTTPS://X.Y', 'me@example.com, x.y+z@a-b.co- a@b mailto:me@x.org xmpp:a@b.c/d /a@b.c', 'https://x.y/**bold** (https://x.y/z) "www.a.b" *https://x.y*', '<https://x.y> <me@x.y> <x:y> <irc://a>', 'https://例え.jp/パス 見てhttps://x.y です',
  '![a.png](attachment:3) ![b\\]c](https://f.x/x.bin#v=2&k=a_b-c) ![](attachment:x) ![t](https://x.y/a.png "T")', '[![i](https://x.y/i)](https://x.y)',
  '<@7> <@&3> <#5> <@x> `<@7>` **<@7>** \\<@7>', '@everyone, @here! a@everyone @everyones @@here _@here_ (@everyone)', '<t:1766534400> <t:1766534400:R> <t:-5:f> <t:9999999999999> <t:8640000000001> <t:1:x>', '<:cat_1:12><:dog_2:34> <:a_:1> <:ok:x> x<:cat_1:5',
  ':smile: :+1: :-1: :nope: :100: a:smile:b ::smile:: :flag-gb: `:smile:`', '🎉 ❤ ❤️ 👨‍👩‍👧‍👦 🇯🇵 👋🏽 1️⃣ 1⃣ © ™ ☺ 🏳️‍🌈 *🎉*', '||a **b** c|| |||| ||a|b|| ||a\n\nb|| **||x||** ||x **y||z** w||', '||`code`|| ||```block```|| ||<@7> https://x.y||', '|| a || b || c ||',
  '<b>bold</b> <br> a <i', '<div>\nblock *x*\n</div>\n\nafter', '<!-- c --> x', '> <div>\n> a', '- <div>\n  a', '&amp; &lt; &#x41; &nope; \\* \\a', '  leading  \n  spaces  \n\ttab', '\u00a0x\u00a0', 'a\u2028b\r\nc\rd', '**日本**語 _ไทย_ **é**x', '_a_b_ snake_case_x __init__ __a__b', '***a** b* **a*b*', '*a\nb* **c\n\nd**',
  '> - a\n>   > b\n> 1. c', '```\n> x', '- a\n\n\n- b', 'a\n- b\n2. c\n1. d', '# a ||b|| :smile: #', '\\# no\n\\> no', '~~a~b~~ ~a~~ ~ a ~', '', '   ', '\n\na', '>', '#', '\u0000a', 'www.', 'http://', 'a www.x.y/[z] !www.x.y', '**https://x.y**', '[x](https://x.y)me@x.y https://x.y.', '[a@b.co](http://x) [www.x.y](http://z)',
  '> quote\n`code` answer', '- a\n`b` c', '>**bold**', '>*it* and **"quoted"**', '**すごい🎉**です', '🎉**bold**🎉', '**(a)**b **a🎉**b _🎉_', '\ue000 \ue001🎉 𝒳', '```🎉\n🎉```', '[🎉](https://x.y/🎉 "🎉") ![🎉](https://x.y/🎉)', '[see https://x.y/a_b) and **bold**', 'line one\\\nline two',
];
// (Somebody's own emoji called as a standard one, `<:cat:12>`, is broken in today's app: none here.)
// Many put together from pieces, to find corners nobody thinks of.
const parts = ['*', '**', '_', '__', '~~', '||', '`', '```', '\n', '\n\n', ' ', 'a', 'b c', '> ', '- ', '1. ', '# ', '\\', '[', '](', ')', '!', '<', '>', '<@7>', '@here', ':smile:', '🎉', '<:cat_1:1>', 'https://x.y/z', 'www.x.y', 'q@x.yz', '<t:1>', '<b>', '&amp;', '.', 'é', '```js\n', '  ', '\n  '];
let seed = 7;
const random = (n) => { seed = (seed * 48271) % 2147483647; return seed % n; };
while (texts.length < 3000) {
  const text = Array.from({ length: 2 + random(12) }, () => parts[random(parts.length)]).join('');
  // Whether `www.a@b.c` is a page or somebody's mail is all the two parsers don't agree on.
  if (!/www\.\S*@/.test(text)) texts.push(text);
}
const only = ['🎉', '🎉 ❤️\n<:cat:12>', '🎉a', '1', '🎉!', 'ℹ', '', ' ', '<:a:1>', '🎉'.repeat(27), '🎉'.repeat(28), 'é🎉', '1️⃣2️⃣'].map((text) => [text, app.isEmojiOnly(text, index)]);
writeFileSync(new URL('data/formatted.json', import.meta.url), `${JSON.stringify({ texts: texts.map((text) => [text, formatted(text)]), only })}\n`);
