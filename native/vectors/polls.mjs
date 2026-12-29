// What came of polls with all kinds of votes and added answers, reactions together, and what's said of calls, for client/src/chat: node native/vectors/polls.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const app = await load(['utils/pollMarkup', 'utils/reactions', 'utils/callLog']);
let seed = 11;
const next = (below) => { seed = (seed * 48271) % 2147483647; return seed % below; };
const pick = (from) => from[next(from.length)];
const ids = ['aaaaaaa1', 'aaaaaaa2', 'aaaaaaa3', 'bbbbbbb1', 'bbbbbbb2', 'bbbbbbb3'];
const round = 'rrrrrrr1';
const answers = ['Cake', 'cake', 'CAKE ', 'Soup', 'Pizza', 'İce', 'a  b', 'x'.repeat(110), 'x'.repeat(111), ''];
const emoji = () => pick([
  () => `poll:${pick(ids)}`, () => `poll:${pick(ids.slice(0, 3))}`, () => `poll:+${JSON.stringify({ i: pick(ids.slice(2)), r: next(8) ? round : 'rrrrrrr2', t: pick(answers) })}`,
  () => `poll:-${pick(ids)}`, () => pick(['👍', '🍕', '<:blob:5>', 'poll:', 'poll:+{}', `poll:+{"i":"bbbbbbb1","r":"${round}","t":"More","x":1}`, 'poll:AAAAAAAA'])])();
const cases = [];
for (let n = 0; n < 400; n += 1) {
  const text = app.pollMarkup({
    question: 'Lunch?', multi: Boolean(next(2)), open: Boolean(next(4)), round, duration: next(2) ? 3600 : null, endedAt: next(5) ? null : 900,
    options: [{ id: ids[0], text: 'Pizza', emoji: '🍕' }, { id: ids[1], text: 'Soup' }, ...(next(2) ? Array.from({ length: next(20) }, (_, at) => ({ id: `ccccc${100 + at}`, text: `${at}` })) : [])].slice(0, 20),
  });
  const reactions = Array.from({ length: next(16) }, (_, at) => ({ id: at + 1, user_id: 1 + next(5), emoji: emoji(), timestamp: next(6) ? 800 + next(3) * 100 + (next(4) ? 0 : 4000) : null }));
  const poll = app.parsePoll(text);
  const [sentAt, postedAt] = [next(5) ? 300 : null, pick([800, 3839, 3840, 5000])];
  const endsAt = app.pollEndsAt(poll, sentAt);
  const full = app.pollWithAnswers(poll, reactions, 1, endsAt);
  const { voters, total, cast } = app.tallyVotes(full, reactions, endsAt);
  const { winners, votes, share } = app.pollResult(full, reactions, endsAt);
  cases.push({
    text, reactions, sentAt, postedAt, endsAt, fits: app.pollEndFits(poll, sentAt, postedAt), over: app.pollEnded(poll, sentAt, postedAt),
    options: full.options.map((o) => [o.id, o.text, o.addedBy ?? null, o.reactionIds ?? null]), voters: full.options.map((o) => voters[o.id]), total, cast,
    winners: winners.map((o) => full.options.indexOf(o)), votes, share, chips: app.groupReactions(reactions).map((one) => [one.emoji, one.userIds]),
  });
}
const contents = [
  ...[0, 59, 60, 119, 3599, 3600, 3660, 7199, 7200, 7320, 90061, 3600.9, -5, '9', null].map((duration) => ({ v: 1, outcome: 'ended', duration, joined: [1] })),
  { v: 1, outcome: 'missed' }, { v: 1, outcome: 'declined', duration: 0 }, { v: 2, outcome: 'ended' }, { v: 1, outcome: 'lost' }, {}, [], null,
].map((one) => JSON.stringify(one));
const calls = [...contents, '{', ''].flatMap((content) => [[true, false], [true, true], [false, false], [false, true]].map(([mine, group]) => {
  const log = app.parseCallLog({ system: 'call', content });
  return [content, mine, group, log && app.callLogText(log, { meId: mine ? 1 : 2, callerId: 1, caller: 'Ann', callee: 'Bob', group })];
}));
const left = [-5, 0, 59, 60, 119, 120, 3599, 3600, 7199, 7200, 86399, 86400, 172799, 172800, 1209600].map((seconds) => [seconds, app.timeLeft(seconds)]);
writeFileSync(new URL('data/polls.json', import.meta.url), `${JSON.stringify({ cases, calls, left })}\n`);
