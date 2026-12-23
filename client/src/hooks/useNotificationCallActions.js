import { useEffect } from 'react';
import { answerWhenRinging, declineWhenRinging } from '../voice/callClient';
import { takePendingCallAction } from '../services/callNotificationActions';
import { isAndroidApp } from '../utils/android';

function act({ action, callId }) {
  if (action === 'answer') answerWhenRinging(callId);
  else if (action === 'decline') declineWhenRinging(callId);
}

// A ringing call's Answer or Decline on a browser's notification (service-worker.js), for the
// logged-in page (from Layout): sent to this page when it's open, or saved for it when the
// worker had to open the app (services/callNotificationActions.js). The Android app's own
// buttons come through useAndroidApp.
export function useNotificationCallActions(user) {
  const loggedIn = Boolean(user?.id);
  useEffect(() => {
    if (!loggedIn || isAndroidApp() || typeof navigator === 'undefined' || !('serviceWorker' in navigator)) return undefined;
    const handler = (event) => {
      if (event.data?.action === 'call' && event.data.callId) act({ action: event.data.call, callId: String(event.data.callId) });
    };
    navigator.serviceWorker.addEventListener('message', handler);
    takePendingCallAction().then((pending) => { if (pending) act(pending); }).catch(() => {});
    return () => navigator.serviceWorker.removeEventListener('message', handler);
  }, [loggedIn]);
}
