import { useRef } from 'react';

// Two taps closer together than this (in time and space) on a touch screen are a double tap.
export const DOUBLE_TAP_MS = 350;
const DOUBLE_TAP_SLOP_PX = 30;

// What keeps its own clicks, so double-clicking it never counts: links, buttons (reactions,
// spoilers, mentions, the hover menu), text boxes (the inline editor), pictures and videos
// (they open the viewer or play), and code, where a double-click selecting a word is wanted.
const OWN_CLICKS = [
  'a', 'button', 'input', 'textarea', 'select', 'label', 'summary', 'video', 'audio', 'iframe',
  'canvas', 'pre', 'code', 'img:not(.emoji)', '[contenteditable]:not([contenteditable="false"])',
  '[role="button"]', '[role="link"]', '[role="slider"]', '[role="checkbox"]', '[role="radio"]',
  '[role="menu"]', '[role="dialog"]', '.message-menu',
].join(', ');

export function keepsOwnClicks(target) {
  const element = target?.nodeType === 1 ? target : target?.parentElement;
  return Boolean(element?.closest?.(OWN_CLICKS));
}

// Double-clicking (with a mouse) or double-tapping (on a touch screen) an element: returns
// `{ props, tap }`, props to spread on it and `tap(event)` for its onClick to call (the row has
// its own onClick). `onDouble()` runs on the second click of the pair, unless either was on
// something with clicks of its own (keepsOwnClicks).
// - Mouse: the browser's dblclick. Its second mousedown is cancelled, so the word under the
//   pointer isn't selected too; dragging and triple-clicking still select as usual.
// - Touch: two taps (clicks, so a long press, a swipe or a scroll never counts: none of them
//   clicks) within DOUBLE_TAP_MS and DOUBLE_TAP_SLOP_PX. A touch screen's own dblclick is
//   ignored, so it isn't counted twice.
export function useDoubleTap(onDouble, { enabled = true } = {}) {
  const pointer = useRef('mouse');
  const lastTap = useRef(null);
  const callback = useRef(onDouble);
  callback.current = onDouble;

  if (!enabled) return { props: {}, tap: () => {} };

  const touch = () => pointer.current === 'touch';
  return {
    props: {
      onPointerDown(e) {
        pointer.current = e.pointerType || 'mouse';
      },
      onMouseDown(e) {
        if (e.detail === 2 && e.button === 0 && !touch() && !keepsOwnClicks(e.target)) e.preventDefault();
      },
      onDoubleClick(e) {
        if (touch() || keepsOwnClicks(e.target)) return;
        callback.current();
      },
    },
    tap(e) {
      if (!touch()) return;
      if (keepsOwnClicks(e.target)) {
        lastTap.current = null;
        return;
      }
      const now = Date.now();
      const last = lastTap.current;
      if (last && now - last.time <= DOUBLE_TAP_MS && Math.hypot(e.clientX - last.x, e.clientY - last.y) <= DOUBLE_TAP_SLOP_PX) {
        lastTap.current = null;
        callback.current();
      } else {
        lastTap.current = { time: now, x: e.clientX, y: e.clientY };
      }
    },
  };
}
