import { describe, it, expect } from 'vitest';
import { createRequire } from 'node:module';
import { HAS, indexedWords, indexMessage, messageMatcher, searchHas, searchText, searchWords } from './messageSearch';

const require = createRequire(import.meta.url);
const server = require('../../../server/searchText.js');

const SAMPLES = [
  'plain words, with punctuation!',
  'hi <@12> and <@&3> in <#4> :) <:party:99>',
  '![holiday.jpg](https://s3.example/a/b#v=1&k=KEY&t=image/jpeg) look',
  '![clip.mp4](https://s3.example/c#v=2&k=K2&t=video/mp4)',
  '![song.ogg](https://s3.example/d#v=1&k=K3&t=audio/ogg) ![GIF](https://klipy.example/g.gif#gif)',
  'see https://example.com/page and ![x](https://pics.example/p.png)',
  'poll:v1:{"q":"Where?","o":[{"id":"aaaa1111","t":"Park"},{"id":"bbbb2222","t":"Beach"}]}',
  'poll:v1:{broken',
  'escaped ![a \\] b](https://s3.example/e#v=1&k=K&t=text/plain)',
  'fwd:v1:{"t":1730000000}\nforwarded <@12> ![clip.mp4](https://s3.example/c#v=2&k=K2&t=video/mp4) https://example.com',
  'fwd:v1:{broken\nnot a forward',
];

describe('messageSearch', () => {
  it("sees a message as guild search's server code does", () => {
    for (const content of SAMPLES) {
      expect(searchText(content)).toBe(server.searchText({ content }));
      expect(searchHas(content)).toBe(server.searchHas({ content }));
      expect(indexMessage(content)).toEqual({ n: indexedWords(content), h: searchHas(content) });
    }
    expect(HAS).toEqual(server.HAS);
  });

  it('finds what a forward forwards, and has:forward', () => {
    expect(searchText(SAMPLES[9])).toBe(searchText(SAMPLES[9].slice(SAMPLES[9].indexOf('\n') + 1)));
    expect(searchHas(SAMPLES[9])).toBe(HAS.forward | HAS.file | HAS.video | HAS.link);
    expect(searchHas(SAMPLES[10]) & HAS.forward).toBe(0);
  });

  it('never keeps an attachment key in the words', () => {
    expect(indexedWords(SAMPLES[2])).toBe('holiday jpg look');
  });

  it('splits words without case or accents', () => {
    expect(searchWords('Crème BRÛLÉE, naïve—café')).toEqual(['creme', 'brulee', 'naive', 'cafe']);
  });

  it('matches like the server: prefixes, exact phrases, emoji as written', () => {
    const entry = (p, s = 1) => ({ s, p, n: indexedWords(p), h: searchHas(p) });
    const m = (params, p) => messageMatcher(params)(entry(p));
    expect(m({ content: 'hol' }, SAMPLES[2])).toBe(true);
    expect(m({ content: 'olid' }, SAMPLES[2])).toBe(false);
    expect(m({ content: '"plain words"' }, SAMPLES[0])).toBe(true);
    expect(m({ content: '"plain word"' }, SAMPLES[0])).toBe(false);
    expect(m({ content: 'plain wor' }, SAMPLES[0])).toBe(true);
    expect(m({ content: 'words plain' }, SAMPLES[0])).toBe(true);
    expect(m({ content: '🎉' }, 'party 🎉')).toBe(true);
    expect(m({ content: '🎉' }, 'party')).toBe(false);
    expect(m({ content: 'party', author_id: [2] }, 'party')).toBe(false);
    expect(m({ mentions: [12] }, SAMPLES[1])).toBe(true);
    expect(m({ has: ['video'] }, SAMPLES[3])).toBe(true);
    expect(m({ has: ['video', 'link'] }, SAMPLES[3])).toBe(false);
    // A stored segment, scanned as bytes, gives the same entries.
    const entries = [entry('plain é \ud83c'), entry('"plain"\n', 2), entry('other')];
    const found = messageMatcher({ content: 'plain' }).scan(new TextEncoder().encode(JSON.stringify(entries)));
    expect([found.length, found.entry(0), found.entry(1)]).toEqual([2, entries[0], entries[1]]);
    expect(() => messageMatcher({}).scan(new TextEncoder().encode('[{'))).toThrow();
    const at = (t) => ({ ...entry('hi'), t });
    expect(messageMatcher({ before_time: 2000 })(at(1999))).toBe(true);
    expect(messageMatcher({ before_time: 2000 })(at(2000))).toBe(false);
    expect(messageMatcher({ after_time: 2000 })(at(2000))).toBe(true);
    expect(messageMatcher({ after_time: 2000 })(at(1999))).toBe(false);
  });
});
