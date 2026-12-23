// Android phone browsers keep a page running with the screen off only while it's doing
// something they treat as a call or as playing: capturing the microphone (Chrome then shows its
// "using your microphone" notification and keeps the tab going) or playing sound you can hear.
// Muted (or deafened), our microphone is let go (voiceClient.js, `stopMicTrackOnMute`, so the
// recording light goes off), and in a quiet channel nothing is heard either: with the screen off
// the browser can then freeze the page, its connection dies, and LiveKit puts us out with no
// sound or message (most likely what dropped people "at random", 2026-12-04). So there, while
// you're in voice and muted, the microphone is held open here: a capture of its own, never
// connected to anything, never sent.
// The browser shows the microphone as in use meanwhile; leaving or unmuting lets it go.
//
// Not iPhones: iOS suspends a page in the background or with the screen locked whatever it's
// doing, so holding the microphone would only light the indicator. Not the Android app: its
// call service keeps it running (Ongoing call in docs/desktop-and-site.md). Not computers.

import { isAndroidApp } from '../utils/android';
import { isAndroidDevice, isMobileDevice } from '../utils/presence';

export const holdsMicrophoneWhileMuted = () => isMobileDevice() && isAndroidDevice() && !isAndroidApp();

// The held capture: { stream (once captured), cancelled }, or null.
let held = null;

// Only once the page may already use the microphone: holding it must never be what asks
// (someone who joined muted and never unmuted would get the browser's question for nothing).
async function allowed() {
  try {
    const status = await navigator.permissions?.query({ name: 'microphone' });
    return status?.state === 'granted';
  } catch {
    return false; // a browser that can't say: not held
  }
}

// Holds the microphone (`audio`: getUserMedia's audio constraints) while `on`, else lets it go.
// A capture that fails (no microphone, not allowed) is simply not held, and not tried again
// until it's let go and wanted afresh.
export function holdMicrophone(on, audio = true) {
  if (!on) {
    if (held) {
      held.cancelled = true;
      held.stream?.getTracks().forEach((track) => track.stop());
      held = null;
    }
    return;
  }
  if (held || !globalThis.navigator?.mediaDevices?.getUserMedia) return;
  const hold = { stream: null, cancelled: false };
  held = hold;
  allowed()
    .then((ok) => (ok && !hold.cancelled ? navigator.mediaDevices.getUserMedia({ audio, video: false }) : null))
    .then((stream) => {
      if (!stream) return;
      if (hold.cancelled) stream.getTracks().forEach((track) => track.stop());
      else hold.stream = stream;
    })
    .catch((err) => console.warn('Could not hold the microphone while muted', err));
}

// Whether a capture is held right now.
export const holdingMicrophone = () => Boolean(held?.stream);
