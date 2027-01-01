import { useSyncExternalStore } from 'react';
import { describeError } from '../utils/errors';
import { connectionTrouble } from '../utils/connection';
import { isInFront, onInFrontChange } from '../utils/inFront';

// Toasts (Errors in docs/client.md): a failure of something that happens out of view (pinning,
// reacting, a setting saved from a menu), shown above the message box for a few seconds.
// Callable from anywhere; Toasts.jsx draws them. At most three; the oldest goes first.
// Also the desktop app's notifications on a Linux desktop that can't show them
// (electron/notificationService.js).

const MAX = 3;
const SHOW_MS = 6000;
const SHOW_WITH_RETRY_MS = 10000;

let toasts = [];
let nextId = 1;
const timers = new Map();
const listeners = new Set();

function emit() {
  listeners.forEach((listener) => listener());
}

export function dismissToast(id) {
  clearTimeout(timers.get(id));
  timers.delete(id);
  const before = toasts.length;
  toasts = toasts.filter((toast) => toast.id !== id);
  if (toasts.length !== before) emit();
}

function startTimer(toast) {
  timers.set(toast.id, setTimeout(() => dismissToast(toast.id), toast.onRetry ? SHOW_WITH_RETRY_MS : SHOW_MS));
}

function add(fields, { wait = false } = {}) {
  const toast = { id: nextId++, ...fields };
  toasts = [...toasts, toast].slice(-MAX);
  for (const [timerId, timer] of timers) {
    if (!toasts.some((t) => t.id === timerId)) {
      clearTimeout(timer);
      timers.delete(timerId);
    }
  }
  if (!wait) startTimer(toast);
  emit();
  return toast.id;
}

// A notification ({ title, body, url, icon, tag }); `onOpen(url)` when it's clicked. Replaces the
// last one with its tag. With the app not in front (in the tray, behind another window) it stays
// until it is, then goes as the others do.
export function showNotificationToast({ title, body, url, icon, tag }, onOpen) {
  if (tag) dismissNotificationToast(tag);
  return add({ title, text: body, icon, tag, onOpen: () => onOpen(url), notification: true }, { wait: !isInFront() });
}

// Takes down the notification tagged `tag`, or all of them.
export function dismissNotificationToast(tag) {
  for (const toast of toasts) {
    if (toast.notification && (tag === undefined || toast.tag === tag)) dismissToast(toast.id);
  }
}

onInFrontChange(() => {
  if (!isInFront()) return;
  for (const toast of toasts) if (!timers.has(toast.id)) startTimer(toast);
});

// `title`: what didn't happen ("Couldn't pin that message"); `error`: what was thrown, or text.
// `onRetry` adds Retry. Errors of the 'offline' kind aren't shown while the connection strip
// already says Voicaw can't be reached. -> the toast's id, or null.
export function showErrorToast(title, error, { onRetry } = {}) {
  const info = describeError(error);
  if (info.kind === 'offline' && connectionTrouble()) return null;
  return add({ title, text: info.text, onRetry: onRetry && info.retryable ? onRetry : null });
}

export function clearToasts() {
  for (const timer of timers.values()) clearTimeout(timer);
  timers.clear();
  toasts = [];
  emit();
}

function subscribe(listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export const getToasts = () => toasts;

export function useToasts() {
  return useSyncExternalStore(subscribe, () => toasts);
}
