// What today's search on the device finds, for client/src/chat/kept/search.rs: node native/vectors/search.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const { indexMessage, messageMatcher, HAS } = await load(['utils/messageSearch']);

const texts = [
  'The quick brown fox, jumping over 1,234.50 lazy dogs!', 'Café ZOË naïve Straße ﬁne ½ x² Ⓐ № ™ ＡＢＣ', 'İstanbul ΟΔΥΣΣΕΥΣ Σίσυφος ǅ',
  'Привет! Ёлка и йод, Как дела?', '今日はとても寒いですね。ガギグ ｶﾞｷﾞ', '안녕하세요 오늘', 'สวัสดีครับ วันนี้อากาศดี', 'हिन्दी में किताब', 'שָׁלוֹם عَرَبِيّ',
  '🎉🍕 party', '<@12> look at <#34> and <:blob:56>', 'https://example.com/page and more', '![cat \\[1\\].png](https://s3.test/uploads/a.bin#v=1&k=K&t=image%2Fpng&s=1)',
  '![v.mp4](https://s3.test/uploads/v.bin#v=2&k=K&n=AAAAAAAAAAAAAAAA&t=video%2Fmp4&s=9)', '![dance](https://e.com/dance.gif#gif)',
  'poll:v1:{"q":"Lunch or crêpes?","o":[{"t":"Pizza"},{"t":"Soup"}]}', 'fwd:v1:{"t":1730000000}\nthe quick one', 'a_b-c.d 𝐀𝐁 e\u0301 \u{1F150}\u24b6 Ⅷ', '',
];
const wanted = [
  {}, { content: 'qui' }, { content: '"quick brown"' }, { content: '"qui brown"' }, { content: 'zoe cafe' }, { content: 'strasse' }, { content: 'fine 1' }, { content: 'istanbul' },
  { content: 'οδυσσευς' }, { content: 'σισυφοσ' }, { content: 'елка иод' }, { content: 'ガギ' }, { content: '今日' }, { content: '안녕' }, { content: 'สวัส' }, { content: 'किताब' }, { content: 'שלום' }, { content: 'عربي' },
  { content: '🎉' }, { content: 'blob' }, { content: 'cat 1' }, { content: 'dance' }, { content: 'crepes' }, { content: 'abc' }, { content: 'ab' }, { content: 'a b c' }, { content: 'é' }, { content: 'viii' }, { content: '!' }, { content: '"' },
  { mentions: [12] }, { mentions: [1] }, ...Object.keys(HAS).filter((has) => has !== 'embed').map((has) => ({ has: [has] })), { has: ['image', 'file'] },
  { author_id: [3, 5] }, { before_time: 4 }, { after_time: 15 }, { after_time: 3, before_time: 5, content: 'о' }, { author_id: [9], content: 'party' },
];
const entries = texts.map((p, i) => ({ i, s: i, t: i, p, ...indexMessage(p) }));
const cases = wanted.map((params) => {
  const match = messageMatcher(params);
  return { params: { ...params, has: (params.has ?? []).reduce((all, has) => all | HAS[has], 0) }, found: entries.filter(match).map(({ i }) => i) };
});
writeFileSync(new URL('data/search.json', import.meta.url), `${JSON.stringify({ entries, cases })}\n`);
