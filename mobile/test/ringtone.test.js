import { describe, it, expect } from 'vitest';
import { readFileSync } from 'fs';
import path from 'path';
import { ringtoneWav, RINGTONE_PATH } from '../ringtone.mjs';
import { SOUNDS } from '../../client/src/sounds/soundList.js';

const here = path.dirname(new URL(import.meta.url).pathname);
const read = (file) => readFileSync(path.join(here, '..', file), 'utf8');

describe("the Android app's ringtone", () => {
  it("is the app's Incoming ring, one repeat long (run node mobile/ringtone.mjs after changing it)", () => {
    const made = ringtoneWav();
    const saved = readFileSync(RINGTONE_PATH);
    expect(saved.length).toBe(made.length);
    expect(saved.subarray(0, 44).equals(made.subarray(0, 44))).toBe(true);
    // Allow a step either way: Math.sin may round differently on another machine.
    let worst = 0;
    for (let i = 44; i < made.length; i += 2) worst = Math.max(worst, Math.abs(saved.readInt16LE(i) - made.readInt16LE(i)));
    expect(worst).toBeLessThanOrEqual(2);
    expect((made.length - 44) / 2 / 24000).toBe(SOUNDS.incomingRing.every / 1000);
  });

  it('is the call channel\'s sound, on a channel id the old default-ringtone channel never had', () => {
    const java = read('android/app/src/main/java/com/voicaw/app/Notifications.java');
    expect(java).toContain('R.raw.ringtone');
    expect(java).toContain('static final String CALLS = "calls_ringtone"');
    expect(java).toContain('deleteNotificationChannel(OLD_CALLS)');
  });
});
