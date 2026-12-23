import { useCallback, useLayoutEffect, useRef } from 'react';
import { onCatchUp } from '../utils/catchUp';

// Runs `fetchNewest` (async) whenever the open chat may have missed messages (utils/catchUp.js),
// while `enabled` (its history is loaded from the server). One at a time: a second signal while
// one runs (the app coming back, then its socket reopening) runs it once more after.
//
// Returns `noteEvent`, for the chat hook to call on every websocket event about the chat. One
// that comes while the history is still loading is lost (the page, asked for before it, replaces
// the list, or nothing listens yet), so then the newest page is fetched again once it's loaded.
export function useCatchUp(fetchNewest, enabled) {
  const fetchRef = useRef(fetchNewest);
  fetchRef.current = fetchNewest;
  const listening = useRef(false);
  const missed = useRef(false);
  const noteEvent = useCallback(() => {
    if (!listening.current) missed.current = true;
  }, []);

  // A layout effect: listening from the moment the history is on screen.
  useLayoutEffect(() => {
    if (!enabled) return undefined;
    let running = false;
    let again = false;
    let stopped = false;
    const run = async () => {
      if (running) {
        again = true;
        return;
      }
      running = true;
      try {
        await fetchRef.current();
      } catch (err) {
        // The next signal (the socket reopening) tries again.
        console.warn('Failed to catch up on the chat', err?.message);
      } finally {
        running = false;
        if (again && !stopped) {
          again = false;
          run();
        }
      }
    };
    const stop = onCatchUp(run);
    listening.current = true;
    if (missed.current) {
      missed.current = false;
      run();
    }
    return () => {
      stopped = true;
      listening.current = false;
      stop();
    };
  }, [enabled]);

  return noteEvent;
}
