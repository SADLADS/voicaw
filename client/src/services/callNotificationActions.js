import { getSetting, setSetting } from './settingsStore';

// A ringing call's Answer or Decline on a browser's notification (pushNotifications.js shows
// the buttons) with no page open: the service worker keeps it here and opens the app, which
// does it once logged in (hooks/useNotificationCallActions.js). Kept in IndexedDB, not in the
// opened page's address, so that no link can answer a call for someone. Good for as long as the
// Android app's Answer (Notifications.java ANSWER_VALID_MS): a call rings for 45 s.
const KEY = 'pendingCallAction';
export const CALL_ACTION_VALID_MS = 75_000;

export function savePendingCallAction(action, callId, now = Date.now()) {
  return setSetting(KEY, { action, callId: String(callId), until: now + CALL_ACTION_VALID_MS });
}

// The action saved for the app to do, once (it's forgotten as it's read), or null.
export async function takePendingCallAction(now = Date.now()) {
  const saved = await getSetting(KEY);
  if (!saved) return null;
  await setSetting(KEY, null);
  if (!(saved.until > now) || !['answer', 'decline'].includes(saved.action) || !saved.callId) return null;
  return { action: saved.action, callId: saved.callId };
}
