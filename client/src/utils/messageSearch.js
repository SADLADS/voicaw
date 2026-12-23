// Searching DMs, group DMs and notes on the device (services/searchIndex.js): what a message
// gives search (the same as guild search's server/searchText.js, a test checks they agree) and
// whether a message matches a search box's parameters (utils/searchQuery.js parseSearch), the
// way the server's guild search does (routes/guildSearch.js). The work is done by the Rust core
// (client/core/src/search.rs); this keeps the functions' JavaScript shapes.
import core from '../core';

// `has:` bits, as the server's (no `embed`: an encrypted chat's link previews come later).
export const HAS = { link: 1, embed: 2, file: 4, image: 8, video: 16, sound: 32, poll: 64, forward: 128 };

export const ENCRYPTED_HAS_VALUES = ['link', 'file', 'image', 'video', 'sound', 'poll', 'forward'];

// Text as words, as the server's index sees them (FTS5 unicode61, diacritics removed): letters
// and digits, lower case, without accents. The core only asks for text that isn't plain ASCII.
const fold = (text) => (text.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? []).join(' ');

const search = new core.MessageSearch(fold);
const decoder = new TextDecoder();

// A message's text -> its `has:` bits.
export const searchHas = (content) => core.searchHas(String(content ?? ''));

// A message's text -> the words search sees: no mention ids, attachments by name (never their
// key-carrying links), GIFs left out, custom emoji by name, a poll's question and answers, a
// forward's text.
export const searchText = (content) => core.searchText(String(content ?? ''));

export const searchWords = (text) => search.words(String(text ?? '')).split(' ').filter(Boolean);

// What the device keeps of a message to search it: the words, space separated.
export const indexedWords = (plaintext) => search.indexedWords(String(plaintext ?? ''));

// Both of what's kept of a message: { n: indexedWords, h: searchHas }.
export function indexMessage(plaintext) {
  const indexed = search.index(String(plaintext ?? ''));
  const space = indexed.indexOf(' ');
  return { n: indexed.slice(space + 1), h: Number(indexed.slice(0, space)) };
}

// The search box's parameters ({ content, author_id, mentions, has, before_time, after_time })
// -> a test of one kept message ({ s: sender id, t: time, p: its text, n: indexedWords, h:
// searchHas }). Times are unix seconds: before `before_time`, at or after `after_time`.
//
// Its `scan(bytes)` tests a whole stored segment (a JSON array of those) without turning it into
// objects: { length (how many match), entry(i) (one of them, parsed) }.
export function messageMatcher(params) {
  const matcher = search.matcher(
    String(params.content ?? ''),
    (params.author_id ?? []).map(String),
    (params.mentions ?? []).map(String),
    (params.has ?? []).reduce((all, v) => all | (HAS[v] ?? 0), 0),
    params.before_time ?? undefined,
    params.after_time ?? undefined
  );
  const match = ({ s, t = NaN, p, n, h = 0 }) => matcher.test(String(s), t, p, n, h);
  match.scan = (bytes) => {
    const at = matcher.scan(bytes);
    if (!at) throw new Error('Unreadable search segment');
    return { length: at.length / 2, entry: (i) => JSON.parse(decoder.decode(bytes.subarray(at[2 * i], at[2 * i + 1]))) };
  };
  return match;
}
