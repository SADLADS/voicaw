import { describe, it, expect, vi, beforeEach } from 'vitest';

const device = vi.hoisted(() => ({ mobile: true, android: true, app: false }));
vi.mock('../utils/android', () => ({ isAndroidApp: () => device.app }));
vi.mock('../utils/presence', () => ({ isMobileDevice: () => device.mobile, isAndroidDevice: () => device.android }));

const { holdMicrophone, holdingMicrophone, holdsMicrophoneWhileMuted } = await import('./holdMicrophone');

const flush = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
};

let permission;
let captures;
function fakeTrack() {
  return { stopped: false, stop() { this.stopped = true; } };
}

beforeEach(() => {
  holdMicrophone(false);
  permission = 'granted';
  captures = [];
  vi.stubGlobal('navigator', {
    permissions: { query: async () => ({ state: permission }) },
    mediaDevices: {
      getUserMedia: vi.fn(async () => {
        const track = fakeTrack();
        captures.push(track);
        return { getTracks: () => [track] };
      }),
    },
  });
});

describe('holdMicrophone', () => {
  it('is only for Android phone browsers', () => {
    expect(holdsMicrophoneWhileMuted()).toBe(true);
    device.app = true;
    expect(holdsMicrophoneWhileMuted()).toBe(false);
    device.app = false;
    device.android = false; // an iPhone
    expect(holdsMicrophoneWhileMuted()).toBe(false);
    device.android = true;
    device.mobile = false;
    expect(holdsMicrophoneWhileMuted()).toBe(false);
    device.mobile = true;
  });

  it('captures once while held and stops it when let go', async () => {
    holdMicrophone(true);
    holdMicrophone(true);
    await flush();
    expect(captures).toHaveLength(1);
    expect(holdingMicrophone()).toBe(true);
    holdMicrophone(false);
    expect(captures[0].stopped).toBe(true);
    expect(holdingMicrophone()).toBe(false);
  });

  it('never asks for the microphone itself', async () => {
    permission = 'prompt';
    holdMicrophone(true);
    await flush();
    expect(navigator.mediaDevices.getUserMedia).not.toHaveBeenCalled();
    expect(holdingMicrophone()).toBe(false);
  });

  it('stops a capture that arrives after being let go', async () => {
    holdMicrophone(true);
    holdMicrophone(false);
    await flush();
    expect(captures.every((track) => track.stopped)).toBe(true);
    expect(holdingMicrophone()).toBe(false);
  });
});
