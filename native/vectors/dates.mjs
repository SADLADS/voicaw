// Dates and times as today's app writes them, for client/src/dates.rs: node native/vectors/dates.mjs
import { writeFileSync } from 'node:fs';
import { load } from './app.mjs';

process.env.TZ = 'Europe/London';
const app = await load(['utils/dateFormat', 'utils/timestamps', 'utils/presence']);
const locales = ['en-GB', 'en-US', 'en-AU', 'en-CA', 'en-IE', 'en-IN', 'en-NZ', 'en-ZA', 'ru-RU', 'ru', 'ja-JP', 'ja', 'th-TH', 'th', 'uk-UA', 'be-BY',
  'de-DE', 'de-AT', 'de-CH', 'fr-FR', 'fr-CA', 'fr-CH', 'es-ES', 'es-MX', 'es-AR', 'pt-BR', 'pt-PT', 'it-IT', 'nl-NL', 'nl-BE', 'sv-SE', 'nb-NO', 'da-DK', 'fi-FI',
  'is-IS', 'pl-PL', 'cs-CZ', 'sk-SK', 'hu-HU', 'ro-RO', 'bg-BG', 'el-GR', 'tr-TR', 'he-IL', 'ar-EG', 'ar-SA', 'fa-IR', 'hi-IN', 'bn-BD', 'ur-PK', 'ko-KR', 'zh-CN', 'zh-TW',
  'zh-HK', 'vi-VN', 'id-ID', 'ms-MY', 'fil-PH', 'et-EE', 'lv-LV', 'lt-LT', 'sl-SI', 'hr-HR', 'sr-RS', 'ca-ES', 'eu-ES', 'gl-ES', 'cy-GB', 'ga-IE', 'ka-GE', 'kk-KZ', 'af-ZA', 'sw-KE'];
const days = [[2026, 8, 3, 16, 7, 5], [2026, 11, 25, 0, 0, 0], [2025, 4, 31, 12, 30, 59], [1999, 0, 1, 9, 5, 0]].map((at) => new Date(...at).getTime());
const now = days[0];
const offs = [-10, 10, -44, 46, -100, 3000, 7200, -40000, 80000, -90000, 86400 * 3, -86400 * 20, 86400 * 27, -86400 * 70, 86400 * 400, -86400 * 900];
// It has the browser's own language by leaving it out.
const { RelativeTimeFormat } = Intl;
Intl.RelativeTimeFormat = function Format(language, options) { return new RelativeTimeFormat(language ?? navigator.language, options); };
const seen = [-50, 0, 59, 60, 3599, 3600, 7300, 86399, 86400, 86400 * 2, 86400 * 3 - 1, 86400 * 5, 86400 * 7 - 1, 86400 * 7, 86400 * 300];
const written = {};
for (const language of locales) {
  Object.defineProperty(globalThis, 'navigator', { value: { language }, configurable: true });
  const each = days.map((at) => ({
    at: at / 1000,
    date: app.formatDate(at), long: ['auto', 'dmy', 'mdy', 'ymd'].map((date) => app.formatLongDate(at, { date })),
    time: ['auto', '12', '24'].flatMap((time) => [false, true].map((seconds) => app.formatTime(at, { time, seconds }))),
    weekday: [false, true].map((short) => app.formatWeekday(at, { short })), dayMonth: ['auto', 'dmy', 'mdy'].map((date) => app.formatDayMonth(at, { date })),
    month: app.formatMonthYear(at), event: app.formatEventTime(at),
  }));
  written[language] = { each, order: app.dateOrder('auto'), relative: offs.map((off) => [off, app.formatRelative(now + off * 1000, now)]), seen: seen.map((ago) => [ago, app.lastSeenText(now / 1000 - ago, now)]) };
}
// Those with a calendar of their own, and one without, on days near and far.
const far = {};
let seed = 7;
const next = (below) => { seed = (seed * 48271) % 2147483647; return seed % below; };
for (const language of ['fa-IR', 'th-TH', 'en-GB']) {
  Object.defineProperty(globalThis, 'navigator', { value: { language }, configurable: true });
  const near = Array.from({ length: 150 }, () => (next(200 * 366) - 70 * 366) * 86400000 + next(86400) * 1000);
  const ends = language === 'en-GB' ? [-62167219200000, -99999999999000, 253402300800000, 999999999999000, 8640000000000000, -8640000000000000] : [];
  far[language] = [...near, ...ends].map((at) => [at, `${app.formatEventTime(at, { time: '24' })} ${app.formatDate(at)}`]);
}
const typedDay = (date) => date && [String(date.getFullYear()).padStart(4, '0'), date.getMonth() + 1, date.getDate()].map((it) => String(it).padStart(2, '0')).join('-');
const typed = ['2026-09-30', '30/09/2026', '9/30/2026', '3.9.2026', '3 / 9/2026', '1/2/26', '31/02/2026', '29.2.2028', '', 'yesterday', '2026/1/2', ' 03-09-2026. ', '1/2/0999'];
const parsed = ['dmy', 'mdy', 'ymd'].map((date) => [date, typed.map((text) => [text, typedDay(app.parseDate(text, { date }))])]);
writeFileSync(new URL('data/dates.json', import.meta.url), `${JSON.stringify({ now: now / 1000, written, far, parsed })}\n`);
