// What today's app says of messages in a line, and the polls it reads, for client/src/chat/brief.rs: node native/vectors/brief.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const app = await load(['utils/attachmentMarkup', 'utils/remarkDiscord', 'emoji/customEmoji', 'utils/mentions', 'utils/pollMarkup']);
const names = [{ 7: 'Ann Smith' }, { 7: { name: 'Admins' } }, { 7: { name: 'general' } }];
// As MessageList's snippet, but for half an emoji at its end, which ours leaves out.
const brief = (text) => app.mentionsToText(app.customEmojiToText(app.hideSpoilers(app.summarizeAttachments(text))), ...names)?.replace(/\s+/g, ' ').trim().slice(0, 300).replace(/[\ud800-\udbff]$/, '') || '…';
const file = (name, more = '') => `![${name}](https://s3.test/uploads/a.bin#v=1&k=K&t=image%2Fpng&s=1${more})`;
const poll = (more, options = [{ id: 'abcdefgh', t: 'Pizza', e: '🍕' }, { id: 'abcdefg1', t: 'Soup' }]) => `poll:v1:${JSON.stringify({ q: 'Lunch?', o: options, ...more })}`;
const polls = [
  poll(), poll({ multi: true, d: 3600, x: 5, h: true }), poll({ open: true, r: 'zzzzzzz1' }), poll({ open: true }), poll({ open: true, r: 'no' }), poll({ open: 'true', r: 'zzzzzzz1' }), poll({ d: 0, x: -1 }),
  poll({ d: 14 * 86400 + 1 }), poll({ d: 1.5 }), poll({ q: '  ' }), poll({ q: 3 }), poll({ q: `${'🎉'.repeat(149)}abc` }), poll({}, []), poll({}, [{ id: 'abcdefgh', t: 'a' }, { id: 'abcdefgh', t: 'b' }]), poll({}, [{ id: 'ABCDEFGH', t: 'a' }]),
  poll({}, [{ id: 'abcdefgh', t: ' ' }]), poll({}, [{ id: 'abcdefgh', t: 'x'.repeat(120), e: 'a b' }]), poll({}, Array.from({ length: 22 }, (_, n) => ({ id: `abcdef${10 + n}`, t: `${n}`, e: 'x'.repeat(63 + n) }))), poll({}, [null]),
  'poll:v1:{', 'poll:v1:null', 'poll:v1:[]', 'poll:v1:{"q":"a"}', ' poll:v1:{"q":"a"}', 'poll:v1:{"q":"Five?","d":5.0,"o":[{"id":"abcdefgh","t":"a"}]}',
];
const texts = [
  'just some words', '', '   ', ' two\n\nlines \t and\u00a0spaces\ufeff ', '**bold** and `code`', 'x'.repeat(400), '🎉'.repeat(160),
  file('cat.png'), `look:${file('cat.png')}here`, `look ${file('cat \\[1\\].png')} here`, `${file('a')}${file('b')}`, `${file('a')} ${file('b')}`, `${file('a')}\n${file('b')}c`, `x${file('a')}${file('b')}`, file(''), file('secret.png', '&sp=1'),
  file('v.webm', '&vm=1&sp=1'), file('v', '&sp=0&sp=1'), '![a](attachment:3)', '![not a file](two words)', '![a\\](b)', '[link](https://example.com)', '![dance](https://e.com/dance.gif#gif)', '![a](b#x&sp=1)',
  '||hidden||', 'a ||one|| b ||two|| c', '||||', '|||a||', '|||a|||', '||a', '||a\nb||', '||\n||', '||a|||', '|| ||', '||🎉||', `||${file('cat.png')}||`,
  '<@7> and <@8>, <@&7> and <@&8>, <#7> and <#8>', '<:blob:56> <:b:5> <:blob:x>', '<@7', '@everyone hi', '||<@7>||', '<t:99999999999999>', '<t:abc>',
  ...polls, 'fwd:v1:{"t":1730000000}\nthe other one', `fwd:v1:{}\n${file('cat.png')}then`, 'fwd:v1:{"t":-1}\n', 'fwd:v1:[]\nno', 'fwd:v1:null\nno', 'fwd:v1:{"t":1}', 'fwd:v1:{\nno', `fwd:v1:{}\n${poll()}`, 'fwd:v1:{}\nfwd:v1:{}\ntwice', 'fwd:v1:{}\n||secret||',
];
const read = (text) => {
  const it = app.parsePoll(text);
  return it && { question: it.question, multi: it.multi, round: it.round, hidden: it.hidden, duration: it.duration, endedAt: it.endedAt, options: it.options.map((o) => [o.id, o.text, o.emoji]) };
};
writeFileSync(new URL('data/brief.json', import.meta.url), `${JSON.stringify({ briefs: texts.map((text) => [text, brief(text)]), polls: polls.map((text) => [text, read(text)]) })}\n`);
