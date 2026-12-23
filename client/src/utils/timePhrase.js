import { dateOrder } from './dateFormat';

// "@time tomorrow 8pm" in the message box (see Timestamps in docs/messages.md): the words after
// @time -> the time they mean (a Date on this device), or null when they can't be read.
// English words, and numbers written any way: "now" (or nothing), "in 2 hours", "in 1h30m",
// "3 days ago", "tomorrow at 8pm", "friday 14:30", "next tuesday noon", "25 dec", "dec 25th
// 2026 9am", "25/12" (in the order dates are shown in, Settings → Date & time), "2026-12-25",
// "tonight", "next week". Like Discord's, it looks forward: a time that's passed today means
// tomorrow, a weekday the next one, a day and month without a year the next one.

const UNIT_MS = {
  s: 1000, sec: 1000, secs: 1000, second: 1000, seconds: 1000,
  m: 60000, min: 60000, mins: 60000, minute: 60000, minutes: 60000,
  h: 3600000, hr: 3600000, hrs: 3600000, hour: 3600000, hours: 3600000,
  d: 86400000, day: 86400000, days: 86400000,
  w: 604800000, wk: 604800000, wks: 604800000, week: 604800000, weeks: 604800000,
};
// Months and years move the calendar rather than adding a fixed length.
const CALENDAR_UNITS = {
  mo: 'month', mon: 'month', mos: 'month', month: 'month', months: 'month',
  y: 'year', yr: 'year', yrs: 'year', year: 'year', years: 'year',
};
const UNIT_WORDS = [...Object.keys(UNIT_MS), ...Object.keys(CALENDAR_UNITS)]
  .sort((a, b) => b.length - a.length).join('|');

const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];
const MONTH_WORDS = '(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)';
const monthIndex = (word) => MONTHS.indexOf(word.slice(0, 3));
const WEEKDAYS = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'];
const WEEKDAY_WORDS = '(sun(?:day)?|mon(?:day)?|tue(?:s(?:day)?)?|wed(?:nesday)?|thu(?:r(?:s(?:day)?)?)?|fri(?:day)?|sat(?:urday)?)';

const PARTS_OF_DAY = { morning: 9, noon: 12, midday: 12, afternoon: 15, evening: 18, tonight: 20, night: 20, midnight: 0 };

function addCalendar(date, unit, amount) {
  const d = new Date(date);
  const day = d.getDate();
  d.setDate(1);
  if (unit === 'month') d.setMonth(d.getMonth() + amount);
  else d.setFullYear(d.getFullYear() + amount);
  // 31 January + 1 month: the end of February, not March.
  const lastDay = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
  d.setDate(Math.min(day, lastDay));
  return d;
}

const amountOf = (word) => (word === 'a' || word === 'an' ? 1 : Number(word));

// "in 2 hours 30 minutes", "in 1h30m", "2 days ago", "an hour ago".
function parseRelative(text, now) {
  const match = text.match(/^(in\s+)?(.+?)(\s+ago)?$/);
  if (!match || Boolean(match[1]) === Boolean(match[3])) return null;
  const sign = match[1] ? 1 : -1;
  const pair = new RegExp(`(\\d+(?:\\.\\d+)?|an?)\\s*(${UNIT_WORDS})(?![a-z])\\s*(?:and\\s+|,\\s*)?`, 'gy');
  let date = new Date(now);
  let found = false;
  let end = 0;
  for (let m = pair.exec(match[2]); m; m = pair.exec(match[2])) {
    const amount = amountOf(m[1]) * sign;
    const unit = m[2];
    if (UNIT_MS[unit]) date = new Date(date.getTime() + amount * UNIT_MS[unit]);
    else if (Number.isInteger(amount)) date = addCalendar(date, CALENDAR_UNITS[unit], amount);
    else return null;
    found = true;
    end = pair.lastIndex;
  }
  return found && end === match[2].length ? date : null;
}

function validDay(year, month, day) {
  const d = new Date(year, month, day);
  return d.getFullYear() === year && d.getMonth() === month && d.getDate() === day;
}

const fullYear = (y) => (y == null ? null : y < 100 ? 2000 + y : y);

// Takes the first match of `pattern` out of `state.rest`; returns its groups or null.
function take(state, pattern) {
  const m = state.rest.match(pattern);
  if (!m) return null;
  state.rest = `${state.rest.slice(0, m.index)} ${state.rest.slice(m.index + m[0].length)}`.replace(/\s+/g, ' ').trim();
  return m;
}

// A day and/or a time of day: "tomorrow 8pm", "25 dec 2026 at 9:30", "next friday".
function parseAbsolute(text, now, order) {
  const state = { rest: text };
  let date = null; // { year|null, month, day } or { offset } (days from today) or { weekday, next }
  let time = null; // { hour, minute, second }
  let relativeDay = false; // today/tomorrow/yesterday keep the current time when none is given
  let tonight = false;

  let m = take(state, /\b(\d{4})-(\d{1,2})-(\d{1,2})\b/);
  if (m) date = { year: Number(m[1]), month: Number(m[2]) - 1, day: Number(m[3]) };
  // 25/12/2026, 25.12.26, 12-25-2026 (three numbers, any separator), or 25/12 (only with a slash,
  // so "8.30" stays a time).
  if (!date && (m = take(state, /\b(\d{1,2})[/.-](\d{1,2})[/.-](\d{2,4})\b/) ?? take(state, /\b(\d{1,2})\/(\d{1,2})\b/))) {
    const [a, b, c] = [m[1], m[2], m[3]].map((v) => (v == null ? null : Number(v)));
    if (order === 'mdy') date = { year: fullYear(c), month: a - 1, day: b };
    else if (order === 'ymd' && c != null) date = { year: fullYear(a), month: b - 1, day: c };
    else date = { year: fullYear(c), month: b - 1, day: a };
  }
  if (!date && (m = take(state, new RegExp(`\\b(\\d{1,2})(?:st|nd|rd|th)?\\s+(?:of\\s+)?${MONTH_WORDS}\\b(?:\\s+(\\d{4}))?`)))) {
    date = { year: m[3] ? Number(m[3]) : null, month: monthIndex(m[2]), day: Number(m[1]) };
  }
  if (!date && (m = take(state, new RegExp(`\\b${MONTH_WORDS}\\s+(\\d{1,2})(?:st|nd|rd|th)?\\b(?:,?\\s+(\\d{4}))?`)))) {
    date = { year: m[3] ? Number(m[3]) : null, month: monthIndex(m[1]), day: Number(m[2]) };
  }
  if (!date && (m = take(state, /\b(today|tonight|tomorrow|tmrw|tmr|yesterday)\b/))) {
    date = { offset: m[1] === 'yesterday' ? -1 : m[1].startsWith('t') && m[1] !== 'today' && m[1] !== 'tonight' ? 1 : 0 };
    relativeDay = true;
    tonight = m[1] === 'tonight';
  }
  if (!date && (m = take(state, new RegExp(`\\b(?:(next|this|last)\\s+)?${WEEKDAY_WORDS}\\b`)))) {
    date = { weekday: WEEKDAYS.indexOf(m[2].slice(0, 3)), which: m[1] ?? null };
  }
  if (!date && (m = take(state, /\bnext\s+(week|month|year)\b/))) {
    const d = m[1] === 'week' ? new Date(now.getTime() + 7 * 86400000) : addCalendar(now, m[1], 1);
    date = { year: d.getFullYear(), month: d.getMonth(), day: d.getDate() };
    relativeDay = true;
  }

  m = take(state, /\b(\d{1,2})(?:[:.](\d{2}))?(?:[:.](\d{2}))?\s*(am|pm|a\.m\.?|p\.m\.?)(?![a-z])/);
  if (m) {
    let hour = Number(m[1]);
    if (hour < 1 || hour > 12) return null;
    if (m[4].startsWith('p') && hour !== 12) hour += 12;
    if (m[4].startsWith('a') && hour === 12) hour = 0;
    time = { hour, minute: Number(m[2] ?? 0), second: Number(m[3] ?? 0) };
  } else if ((m = take(state, /\b(\d{1,2})[:.](\d{2})(?:[:.](\d{2}))?\b/))) {
    time = { hour: Number(m[1]), minute: Number(m[2]), second: Number(m[3] ?? 0) };
  } else if ((m = take(state, /\b(morning|noon|midday|afternoon|evening|tonight|night|midnight)\b/))) {
    time = { hour: PARTS_OF_DAY[m[1]], minute: 0, second: 0 };
    if (m[1] === 'midnight' && !date) date = { offset: 1 };
  } else if ((m = take(state, /^(?:at\s+)?(\d{1,2})$/))) {
    // "tomorrow at 8": a bare hour, only when it's all that's left.
    time = { hour: Number(m[1]), minute: 0, second: 0 };
  }
  if (tonight && !time) time = { hour: PARTS_OF_DAY.tonight, minute: 0, second: 0 };
  if (time && (time.hour > 23 || time.minute > 59 || time.second > 59)) return null;

  // Words that only join the others.
  state.rest = state.rest.replace(/\b(at|on|the|of|in|around|by)\b|[,]/g, ' ').trim();
  if (state.rest || (!date && !time)) return null;

  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  let day;
  if (!date) {
    day = today;
  } else if (date.offset != null) {
    day = new Date(today.getFullYear(), today.getMonth(), today.getDate() + date.offset);
  } else if (date.weekday != null) {
    let ahead = (date.weekday - today.getDay() + 7) % 7;
    if (date.which === 'next' && ahead === 0) ahead = 7;
    if (date.which === 'last') ahead = ahead === 0 ? -7 : ahead - 7;
    day = new Date(today.getFullYear(), today.getMonth(), today.getDate() + ahead);
  } else {
    const year = date.year ?? today.getFullYear();
    if (!validDay(year, date.month, date.day) && !(date.year == null && validDay(year + 1, date.month, date.day))) return null;
    day = new Date(year, date.month, date.day);
    if (date.year == null && (day < today || !validDay(year, date.month, date.day))) day = new Date(year + 1, date.month, date.day);
  }

  const result = new Date(day);
  if (time) result.setHours(time.hour, time.minute, time.second, 0);
  else if (relativeDay) result.setHours(now.getHours(), now.getMinutes(), now.getSeconds(), 0);
  else result.setHours(12, 0, 0, 0);
  // Only a time, already gone today: tomorrow's.
  if (!date && result < now) result.setDate(result.getDate() + 1);
  // "friday 9am" on a Friday at 10am: next week's.
  if (date?.weekday != null && !date.which && result < now) result.setDate(result.getDate() + 7);
  return result;
}

// `now` a Date (or ms); `order` 'dmy' | 'mdy' | 'ymd' for numeric dates (default: as dates are shown).
export function parseTimePhrase(phrase, { now = new Date(), order = dateOrder() } = {}) {
  const ref = new Date(now);
  const text = String(phrase ?? '').toLowerCase().replace(/\s+/g, ' ').trim().replace(/[.!?]+$/, '');
  if (text === '' || text === 'now' || text === 'right now') return ref;
  const result = parseRelative(text, ref) ?? parseAbsolute(text, ref, order);
  return result && Number.isFinite(result.getTime()) ? result : null;
}

// What's before the cursor in the message box, for "@time": `{ phrase, length }` when it ends
// with "@time" (phrase null: the people called "time..." are suggested too) or "@time words"
// (phrase the words), `length` the characters from the "@"; else null. Not "a@time", "@timer".
const TIME_SHORTCUT = /(?:^|[\s([{])(@time(?:\s([^@<>\n]{0,80}))?)$/i;
export function timeShortcutOf(beforeCaret) {
  const m = TIME_SHORTCUT.exec(beforeCaret ?? '');
  if (!m) return null;
  return { phrase: m[2] ?? null, length: m[1].length };
}

// "@t", "@ti", "@tim": on the way to "@time".
export const startsTimeShortcut = (mentionQuery) =>
  Boolean(mentionQuery) && mentionQuery.length < 4 && 'time'.startsWith(mentionQuery.toLowerCase());

// The formats offered for a time, most useful first.
export const TIME_SHORTCUT_STYLES = ['f', 'F', 'R', 't', 'T', 'd', 'D'];
export function timestampSuggestions(date) {
  if (!date) return [];
  const unix = Math.floor(date.getTime() / 1000);
  return TIME_SHORTCUT_STYLES.map((style) => ({ kind: 'timestamp', unix, style }));
}
