import { useCallback, useEffect, useRef, useSyncExternalStore } from 'react';
import { isInFront, onInFrontChange } from '../utils/inFront';
import { isOfflineMode } from '../utils/offlineMode';

// Whether the app is in front of you (utils/inFront.js). The open chat counts as unread while it
// isn't.
export function useInFront() {
  return useSyncExternalStore(onInFrontChange, isInFront);
}

// A read that failed (a phone that has just woken, its network not back yet) is tried again.
const RETRY_MS = 5000;
const MAX_TRIES = 6;

// For a chat's hook: `read(run)` marks the chat read now if the app is in front, or as soon as it
// is. Only the latest `run` waits, and none once the chat (`chatKey`) is left. `run({ opening })`
// resolves to false if it failed; `opening` stays true if the read it replaced was the one on
// opening the chat, which says where the "New" divider goes.
export function useReadInFront(chatKey) {
  // { run, opening, tries } waiting to be sent, and the retry's timer.
  const waiting = useRef(null);
  const latest = useRef(null);
  const timer = useRef(null);

  const send = useCallback(async () => {
    clearTimeout(timer.current);
    const read = waiting.current;
    if (!read || !isInFront()) return;
    waiting.current = null;
    const failed = await read.run({ opening: read.opening }) === false;
    // Not if the chat was left, or a newer read has gone since.
    if (!failed || waiting.current || latest.current !== read || read.tries + 1 >= MAX_TRIES) return;
    read.tries += 1;
    waiting.current = read;
    timer.current = setTimeout(send, RETRY_MS);
  }, []);

  useEffect(() => {
    const unsubscribe = onInFrontChange(send);
    return () => {
      waiting.current = null;
      latest.current = null;
      clearTimeout(timer.current);
      unsubscribe();
    };
  }, [chatKey, send]);

  return useCallback((run, { opening = false } = {}) => {
    if (isOfflineMode()) return;
    latest.current = { run, opening: opening || Boolean(waiting.current?.opening), tries: 0 };
    waiting.current = latest.current;
    send();
  }, [send]);
}
