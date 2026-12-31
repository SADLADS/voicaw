// Whether the app is in front of you: its window (or tab) visible and focused. A chat only counts
// as read then: one left open behind another window, or on a phone in a pocket, keeps its unread
// dot and its notifications until you come back to it.

export const isInFront = () => typeof document === 'undefined'
  || (document.visibilityState === 'visible' && document.hasFocus());

// `callback(inFront)` each time that changes (and on a focus that didn't change it: a blur can go
// unreported).
const listeners = new Set();
let last = isInFront();

function check(always = false) {
  const now = isInFront();
  if (now === last && !always) return;
  last = now;
  for (const listener of [...listeners]) listener(now);
}

if (typeof window !== 'undefined' && typeof document !== 'undefined') {
  for (const type of ['focus', 'blur', 'pageshow']) window.addEventListener(type, () => check(true));
  document.addEventListener('visibilitychange', () => check(true));
  // In case a browser gave the page focus without saying so.
  for (const type of ['pointerdown', 'keydown']) window.addEventListener(type, () => check(), { capture: true, passive: true });
}

export function onInFrontChange(callback) {
  listeners.add(callback);
  return () => listeners.delete(callback);
}
