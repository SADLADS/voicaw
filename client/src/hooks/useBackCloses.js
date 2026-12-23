import { useCallback, useEffect, useRef, useState } from 'react';
import { closedOnTop, newToken, overlayClosed, pushOverlay } from '../utils/overlayHistory';

// Something full screen that the back button (Android's especially) closes, like the image
// viewer (ImageViewerProvider): showing it adds a history entry marked `mark`, over the same
// URL and keeping the router's state, and leaving that entry closes it. Each showing marks its
// entry with its own token, so landing on an older marked entry (left by one that went away
// while open) still counts as leaving. Returns [open, show, close]; close goes back when its
// entry is the current one.
export function useBackCloses(mark) {
  const [open, setOpen] = useState(false);
  const token = useRef(null);

  const show = useCallback(() => {
    token.current = newToken();
    pushOverlay(mark, token.current);
    setOpen(true);
  }, [mark]);

  const close = useCallback(() => {
    if (window.history.state?.[mark] === token.current) window.history.go(-1 - closedOnTop()); // popstate closes it
    else setOpen(false);
  }, [mark]);

  useEffect(() => {
    if (!open) return undefined;
    const onPopState = () => {
      if (window.history.state?.[mark] !== token.current) setOpen(false);
    };
    window.addEventListener('popstate', onPopState);
    return () => window.removeEventListener('popstate', onPopState);
  }, [open, mark]);

  return [open, show, close];
}

// The same for something whose open state is kept elsewhere, like the message box's panels on
// a phone (emoji, the + panel) and the phone's menus: while `open`, an entry marked `mark` is in
// history and leaving it calls `onClose`; closing it any other way takes the entry back out a
// moment later (overlayClosed), unless something opened in its place by then.
export function useBackClosesWhile(open, onClose, mark) {
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    if (!open) return undefined;
    const token = newToken();
    pushOverlay(mark, token);
    const onPopState = () => {
      if (window.history.state?.[mark] !== token) onCloseRef.current();
    };
    window.addEventListener('popstate', onPopState);
    return () => {
      window.removeEventListener('popstate', onPopState);
      overlayClosed(token);
    };
  }, [open, mark]);
}
