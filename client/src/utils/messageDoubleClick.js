import { useSyncExternalStore } from 'react';

// What double-clicking (double-tapping, on a touch screen) a message does, per device like the
// theme (localStorage `messageDoubleClick`, JSON { action, emoji }; never sent to the server):
// action 'none' (the default: a double-click selects a word, as anywhere), 'reply' (replies to
// it) or 'react' (toggles your reaction with `emoji`: a standard emoji's text or a custom one's
// `<:name:id>`). Settings → Appearance → Double-click on a message; MessageRow acts on it
// (hooks/useMessageDoubleClick.js).

export const DOUBLE_CLICK_ACTIONS = ['none', 'reply', 'react'];
export const DEFAULT_DOUBLE_CLICK_EMOJI = '\u{1F44D}'; // 👍
const STORAGE_KEY = 'messageDoubleClick';
const DEFAULTS = Object.freeze({ action: 'none', emoji: DEFAULT_DOUBLE_CLICK_EMOJI });
const listeners = new Set();

function valid(saved) {
  const action = DOUBLE_CLICK_ACTIONS.includes(saved?.action) ? saved.action : DEFAULTS.action;
  const emoji = typeof saved?.emoji === 'string' && saved.emoji.trim() && saved.emoji.length <= 100
    ? saved.emoji
    : DEFAULTS.emoji;
  return action === DEFAULTS.action && emoji === DEFAULTS.emoji ? DEFAULTS : Object.freeze({ action, emoji });
}

function load() {
  try {
    return valid(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null'));
  } catch {
    return DEFAULTS;
  }
}

let setting = load();

export function getMessageDoubleClick() {
  return setting;
}

// Changes some of { action, emoji }.
export function setMessageDoubleClick(changes) {
  setting = valid({ ...setting, ...changes });
  try {
    if (setting === DEFAULTS) localStorage.removeItem(STORAGE_KEY);
    else localStorage.setItem(STORAGE_KEY, JSON.stringify(setting));
  } catch {
    // Not remembered, then.
  }
  listeners.forEach((listener) => listener());
}

// Another tab of the app changed it: follow.
if (typeof window !== 'undefined') {
  window.addEventListener('storage', (e) => {
    if (e.key !== STORAGE_KEY && e.key !== null) return;
    setting = load();
    listeners.forEach((listener) => listener());
  });
}

function subscribe(listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useMessageDoubleClick() {
  return useSyncExternalStore(subscribe, getMessageDoubleClick, getMessageDoubleClick);
}
