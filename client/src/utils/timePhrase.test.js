import { describe, expect, it } from 'vitest';
import { parseTimePhrase, startsTimeShortcut, timeShortcutOf } from './timePhrase';

// Wednesday 9 December 2026, 14:30:15 on this device.
const now = new Date(2026, 11, 9, 14, 30, 15);
const parse = (phrase, order = 'dmy') => parseTimePhrase(phrase, { now, order });
const at = (...parts) => new Date(...parts);

describe('parseTimePhrase', () => {
  it('reads nothing or "now" as now', () => {
    expect(parse('')).toEqual(now);
    expect(parse('  now ')).toEqual(now);
  });

  it('reads relative times', () => {
    expect(parse('in 2 hours')).toEqual(at(2026, 11, 9, 16, 30, 15));
    expect(parse('in an hour')).toEqual(at(2026, 11, 9, 15, 30, 15));
    expect(parse('in 1h30m')).toEqual(at(2026, 11, 9, 16, 0, 15));
    expect(parse('in 2 hours and 15 minutes')).toEqual(at(2026, 11, 9, 16, 45, 15));
    expect(parse('in 3 days')).toEqual(at(2026, 11, 12, 14, 30, 15));
    expect(parse('in 2 weeks')).toEqual(at(2026, 11, 23, 14, 30, 15));
    expect(parse('in 1 month')).toEqual(at(2027, 0, 9, 14, 30, 15));
    expect(parse('in a year')).toEqual(at(2027, 11, 9, 14, 30, 15));
    expect(parse('5 minutes ago')).toEqual(at(2026, 11, 9, 14, 25, 15));
    expect(parse('2 days ago')).toEqual(at(2026, 11, 7, 14, 30, 15));
  });

  it('keeps a month at the end of a shorter one', () => {
    expect(parseTimePhrase('in 1 month', { now: at(2027, 0, 31, 9), order: 'dmy' })).toEqual(at(2027, 1, 28, 9));
  });

  it('reads times of day, tomorrow when already gone', () => {
    expect(parse('8pm')).toEqual(at(2026, 11, 9, 20, 0, 0));
    expect(parse('8:15 pm')).toEqual(at(2026, 11, 9, 20, 15, 0));
    expect(parse('9am')).toEqual(at(2026, 11, 10, 9, 0, 0));
    expect(parse('12am')).toEqual(at(2026, 11, 10, 0, 0, 0));
    expect(parse('12pm')).toEqual(at(2026, 11, 10, 12, 0, 0));
    expect(parse('18:45')).toEqual(at(2026, 11, 9, 18, 45, 0));
    expect(parse('8.30')).toEqual(at(2026, 11, 10, 8, 30, 0));
    expect(parse('at noon')).toEqual(at(2026, 11, 10, 12, 0, 0));
    expect(parse('midnight')).toEqual(at(2026, 11, 10, 0, 0, 0));
  });

  it('reads days', () => {
    expect(parse('tomorrow')).toEqual(at(2026, 11, 10, 14, 30, 15));
    expect(parse('tomorrow at 8pm')).toEqual(at(2026, 11, 10, 20, 0, 0));
    expect(parse('tomorrow at 8')).toEqual(at(2026, 11, 10, 8, 0, 0));
    expect(parse('yesterday 9am')).toEqual(at(2026, 11, 8, 9, 0, 0));
    expect(parse('today 5pm')).toEqual(at(2026, 11, 9, 17, 0, 0));
    expect(parse('tonight')).toEqual(at(2026, 11, 9, 20, 0, 0));
    expect(parse('tonight 10pm')).toEqual(at(2026, 11, 9, 22, 0, 0));
    expect(parse('noon tomorrow')).toEqual(at(2026, 11, 10, 12, 0, 0));
  });

  it('reads weekdays, looking forward', () => {
    expect(parse('friday')).toEqual(at(2026, 11, 11, 12, 0, 0));
    expect(parse('fri 7pm')).toEqual(at(2026, 11, 11, 19, 0, 0));
    expect(parse('wednesday 9am')).toEqual(at(2026, 11, 16, 9, 0, 0));
    expect(parse('wednesday 6pm')).toEqual(at(2026, 11, 9, 18, 0, 0));
    expect(parse('next wednesday 6pm')).toEqual(at(2026, 11, 16, 18, 0, 0));
    expect(parse('last monday')).toEqual(at(2026, 11, 7, 12, 0, 0));
    expect(parse('next week')).toEqual(at(2026, 11, 16, 14, 30, 15));
  });

  it('reads dates', () => {
    expect(parse('25 dec')).toEqual(at(2026, 11, 25, 12, 0, 0));
    expect(parse('25th of December 2027 at 9:30am')).toEqual(at(2027, 11, 25, 9, 30, 0));
    expect(parse('dec 25th, 2026 6pm')).toEqual(at(2026, 11, 25, 18, 0, 0));
    expect(parse('1 jan')).toEqual(at(2027, 0, 1, 12, 0, 0));
    expect(parse('2026-12-31 23:59')).toEqual(at(2026, 11, 31, 23, 59, 0));
    expect(parse('25/12')).toEqual(at(2026, 11, 25, 12, 0, 0));
    expect(parse('3/1/27 8pm')).toEqual(at(2027, 0, 3, 20, 0, 0));
    expect(parse('3/1/27 8pm', 'mdy')).toEqual(at(2027, 2, 1, 20, 0, 0));
    expect(parse('25.12.2026')).toEqual(at(2026, 11, 25, 12, 0, 0));
  });

  it("doesn't read what isn't a time", () => {
    expect(parse('banana')).toBeNull();
    expect(parse('tomorrow banana')).toBeNull();
    expect(parse('31 feb')).toBeNull();
    expect(parse('25:00')).toBeNull();
    expect(parse('13pm')).toBeNull();
    expect(parse('in')).toBeNull();
    expect(parse('in 2 hours ago')).toBeNull();
  });
});

describe('timeShortcutOf', () => {
  it('finds "@time" and the words after it', () => {
    expect(timeShortcutOf('@time')).toEqual({ phrase: null, length: 5 });
    expect(timeShortcutOf('see you (@Time ')).toEqual({ phrase: '', length: 6 });
    expect(timeShortcutOf('ok @time tomorrow 8pm')).toEqual({ phrase: 'tomorrow 8pm', length: 18 });
  });

  it('ignores "@timer", "a@time" and an "@time" before a mention', () => {
    expect(timeShortcutOf('@timer')).toBeNull();
    expect(timeShortcutOf('me@time')).toBeNull();
    expect(timeShortcutOf('@time with @bob')).toBeNull();
  });

  it('knows "@t" to "@tim" lead there', () => {
    expect(['t', 'Ti', 'tim'].every(startsTimeShortcut)).toBe(true);
    expect(['', 'time', 'tx', 'b'].some(startsTimeShortcut)).toBe(false);
  });
});
