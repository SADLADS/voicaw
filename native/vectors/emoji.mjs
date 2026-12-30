// What today's app finds when somebody searches for an emoji, for client/src/emoji/all.rs: node native/vectors/emoji.mjs
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const { buildEmojiIndex, reactionShortName } = await load(['emoji/emojiIndex', 'utils/reactions']);
const index = buildEmojiIndex(createRequire(import.meta.url)('@emoji-mart/data/sets/15/twitter.json'));
const wanted = [
  '', ':', ' ', 'smile', ':smi', ':smile:', '::smile::', 'heart eyes', 'eyes heart', 'thumbs up', 'thumb', '+1', '-1', '100', '1234', '12', 'a', 'e', 'fl', 'Flag: J', 'flag jap', 'jp',
  'FIRE', 'on f', 'face with', 'with tears', 'tears of j', 'piñ', 'pinata', 'man-', 'woman_h', 'dog', 'dog  face', ' cat ', 'xyzzy', 'red heart', 'o', 'ok', 'cote', 'côte', 'é', 'face_', 'good', 'good hand', 'party', '1st', '#', 'keycap', 'не', ':)', '.*',
];
const texts = ['👍', '👍🏽', '❤️', '❤', '🏳️‍🌈', '<:pog:12>', '<:p:1>', ' 👍', '👍👍', 'x', '', '1️⃣', '☺️'];
writeFileSync(new URL('data/emoji.json', import.meta.url), `${JSON.stringify({
  searches: Object.fromEntries(wanted.map((it) => [it, index.search(it).map(({ id }) => id)])),
  codes: Object.fromEntries(texts.map((it) => [it, reactionShortName(it, index)])),
  kinds: index.categories.map(({ emojis }) => emojis.map(({ id }) => id)),
})}\n`);
