// Making, changing and voting in polls, for client/src/chat/polling.rs: node native/vectors/polling.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

const app = await load(['utils/pollMarkup']);
let seed = 23;
const next = (below) => { seed = (seed * 48271) % 2147483647; return seed % below; };
const pick = (from) => from[next(from.length)];
const ids = ['aaaaaaa1', 'aaaaaaa2', 'aaaaaaa3', 'bbbbbbb1', 'bbbbbbb2'];
const round = 'rrrrrrr1';
const made = () => app.pollMarkup({
  question: pick(['Lunch?', 'A "quote" \\ and\nlines\t\u0001\u007f é😀', 'a/b </script>\u2028']), multi: Boolean(next(2)), open: Boolean(next(4)), round, hidden: !next(3), duration: next(4) ? pick(app.POLL_DURATIONS).seconds : null, endedAt: next(8) ? null : 800,
  options: [{ id: ids[0], text: 'Pizza', emoji: '🍕' }, { id: ids[1], text: 'Soup' }, { id: ids[2], text: 'ÅB', emoji: '<:blob:5>' }, ...Array.from({ length: next(5) ? 0 : 17 }, (_, at) => ({ id: `ccccc${100 + at}`, text: `${at}` }))],
});
const emoji = () => (next(3) ? `poll:${pick(ids)}` : pick([`poll:+${JSON.stringify({ i: pick(ids.slice(3)), r: next(3) ? round : 'rrrrrrr2', t: pick(['Cake', 'soup', 'Tea']) })}`, 'poll:dddddddd', '👍', `poll:-${ids[3]}`]));
const votes = Array.from({ length: 100 }, () => {
  const text = made();
  const poll = app.parsePoll(text);
  const reactions = Array.from({ length: next(12) }, (_, at) => ({ id: at + 1, user_id: 1 + next(3), emoji: emoji(), timestamp: 100 + at }));
  const full = app.pollWithAnswers(poll, reactions, 1);
  const chosen = Array.from({ length: next(4) }, () => pick([...ids, 'dddddddd']));
  const { remove, add } = app.planVotes(full, reactions, 2, chosen);
  const { voters } = app.tallyVotes(full, reactions);
  const others = (me) => Object.values(voters).flat().some((id) => id !== me);
  const can = [[1, false], [2, false], [1, true], [2, true]].map(([me, hidden]) => full.options.map((one) => app.canRemoveAnswer({ addedBy: null, ...one }, { userId: me, authorId: 1, voters, hidden, othersVoted: others(me) })));
  const said = ['', ' \n ', 'SOUP ', 'åb', 'More', ' a \u0000 b\u007fc\u00a0d ', 'x'.repeat(110), 'x'.repeat(111), '"\\'].map((one) => [one, app.answerProblem(full, one), poll.open ? app.answerKey({ id: 'aaaaaaa9', round, text: app.cleanAnswer(one) }) : null]);
  return { text, ended: app.pollMarkup(app.endPoll(poll, 900)), reactions, chosen, plan: [remove.map((one) => one.id).sort((a, b) => a - b), add], can, said };
});
const edits = Array.from({ length: 100 }, () => {
  const text = made();
  const poll = app.parsePoll(text);
  const options = poll.options.filter(() => next(8)).map((one) => ({ ...one, ...(next(6) ? {} : { text: 'Else' }), ...(next(6) ? {} : { emoji: pick([null, '👍']) }) }));
  if (!next(3) || !options.length) options.splice(next(options.length + 1), 0, { text: 'New', emoji: pick([null, '👍']) });
  const question = next(3) ? poll.question : 'Another?';
  const now = app.editedPoll(poll, { question, options });
  const known = (id) => (poll.options.some((one) => one.id === id) ? id : null);
  return {
    text, question, options, loses: app.editResetsVotes(poll, { question, options }),
    edited: [now.question, now.multi, now.open ? now.round === poll.round : null, now.hidden, now.duration, now.endedAt, now.options.map((one) => [known(one.id), one.text, one.emoji])],
  };
});
writeFileSync(new URL('data/polling.json', import.meta.url), `${JSON.stringify({ votes, edits, durations: app.POLL_DURATIONS.map((one) => [one.seconds, one.label]) })}\n`);
