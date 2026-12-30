// What's offered while somebody types, and the times today's app reads in words, for client/src/suggestions.rs and
// client/src/dates/phrase.rs: node native/vectors/phrases.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

process.env.TZ = 'Europe/London';
const { parseTimePhrase, searchMentions, searchChannels } = await load(['utils/timePhrase', 'utils/mentions']);

const days = ['', 'today', 'tonight', 'tomorrow', 'tmrw', 'yesterday', 'friday', 'next wed', 'this wednesday', 'last mon', 'thurs', 'last wednesday', 'next week', 'next month', 'next year',
  '25 dec', 'dec 25th', '1st of january', '29 feb', '31 feb', '31 mar', 'sept 3, 2027', '25th of december 2027', '3 may 0050', '2026-12-31', '2026-2-30', '0050-01-01', '25/12', '3/1', '3/1/27', '25.12.2026', '12-25-2026', '27/3/28', '1/2/345'];
const times = ['', '8pm', '8:15 pm', 'at 9 a.m.', '12am', '12pm', '13pm', '0am', '18:45', '8.30', '1:30', '25:00', '10:61', '8:30:15', 'noon', 'at midnight', 'in the evening', 'night', 'at 8', '8', '24', '99'];
const others = ['now', 'Right NOW!', ' now ', 'now .', 'in 2 hours', 'in an hour', 'in a minute', 'in 1h30m', 'in 1h 30', 'in 2 hours and 15 minutes', 'in 2 hours, 15 mins', 'in 2 hoursand 15 mins', 'in 3 days', 'in 2 weeks', 'in 1 month', 'in 13 months', 'in a year', 'in 4 yrs 2 mo 3 d',
  'in 1.5 hours', 'in 1.5 months', 'in 0.001 s', '5 minutes ago', '2 days ago', 'a month ago', '1 year and 1 day ago', 'an hour ago', 'in 2 hours ago', 'in', 'ago', 'in ago', 'in 5', 'in 5 bananas', '2 hours', 'in 99999999999999999999 days', 'in 999999 years', 'in 300000 days ago',
  'banana', 'tomorrow banana', 'noon tomorrow', '8pm on friday', 'friday 8pm.', 'friday, 8pm', '8 pm tomorrow at', 'the', 'at', 'on the 3rd', 'the 3rd of may at 9:30am', 'may', 'may 5', 'mayday', '3 mayor', 'saturday sunday', 'today tomorrow', 'tomorrow 8pm 9pm', '8pm9', '8pmx', '８pm', 'morgen', 'İn 2 hours', '2026-12-25 25/12', 'by noon', 'around 5pm', 'midnight friday'];
const phrases = [...days.flatMap((day) => times.map((time) => `${day} ${time}`)), ...times.slice(1).map((time) => `${time} tomorrow`), ...others];
// A Wednesday; ends of months; around the clock's changes, and in the hour that comes twice.
const nows = [new Date(2026, 11, 9, 14, 30, 15, 250), new Date(2027, 0, 31, 9), new Date(2028, 1, 29, 23, 59, 59, 999), new Date(2027, 2, 27, 1, 30), new Date(2026, 9, 25, 0, 0, 0), new Date(Date.UTC(2026, 9, 25, 1, 30))];
const read = nows.flatMap((now) => ['dmy', 'mdy', 'ymd'].map((order) => ({ now: now.getTime(), order,
  found: phrases.map((phrase) => {
    const at = parseTimePhrase(phrase, { now, order });
    // Later than that there are no years here.
    return at && at.getFullYear() <= 9999 ? at.getTime() : null;
  }) })));

const person = (id, username, display_name) => ({ id, username, display_name });
const people = [person(1, 'hannah'), person(2, 'bob', 'Ánnie'), person(3, 'anna', 'Zed'), person(4, 'otto', 'andy'), person(5, 'ben', 'BEN'), person(6, 'ivan', 'Иван'), person(7, 'timo', 'Time Lord'), person(8, 'x', 'élan'), person(9, 'y', 'Eve')];
const crowd = Array.from({ length: 20 }, (_, n) => person(n + 10, `eve${n}`));
const roles = ['Anniversary', 'events', 'Evening', 'Never', 'eve', 'Bots'].map((name, n) => ({ id: n + 1, name, color: null }));
const channels = ['general', 'Gen-z', 'agenda', 'off-topic', 'general-2'].map((name, id) => ({ id, name, type: 'text' }));
const mentions = [people, crowd, []].flatMap((who, group) => [false, true].flatMap((everyone) => ['', 'an', 'AN', 'e', 'eve', 'every', 'time', 'b', 'и', 'é', 'here', 'zz'].flatMap((query) => [3, 9, 10].map((limit) => ({
  group, everyone, query, limit, found: searchMentions({ people: who, roles: everyone ? roles : [], everyone }, query, limit).map(({ kind, id, name }) => [kind, id ?? null, name]),
})))));
writeFileSync(new URL('data/phrases.json', import.meta.url), `${JSON.stringify({
  phrases, read, people: [people, crowd, []].map((who) => who.map((one) => [one.id, one.display_name ?? one.username, one.username])), roles: roles.map(({ id, name }) => [id, name]), mentions,
  channels: { all: channels.map(({ id, name }) => [id, name]), found: Object.fromEntries(['', 'gen', 'GEN', 'o', 'zz'].map((query) => [query, searchChannels(channels, query).map(({ id }) => id)])) },
})}\n`);
