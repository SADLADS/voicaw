import { describe, it, expect, vi } from 'vitest';
import { captureProcessSound } from './processStreamSound';

// MediaStreamTrackGenerator and AudioData stand-ins.
class FakeGenerator {
  constructor(init) {
    this.init = init;
    this.readyState = 'live';
    this.written = [];
    this.closed = false;
    this.writable = {
      getWriter: () => ({
        write: async (data) => { this.written.push(data); },
        close: async () => { this.closed = true; },
      }),
    };
    FakeGenerator.last = this;
  }

  stop() {
    this.readyState = 'ended';
  }
}

class FakeAudioData {
  constructor(init) {
    Object.assign(this, init);
  }
}

function fakeBridge(result = { id: 7, sampleRate: 48000, channels: 2 }) {
  let listener = null;
  return {
    start: vi.fn(async () => result),
    stop: vi.fn(),
    onData: vi.fn((callback) => {
      listener = callback;
      return () => { listener = null; };
    }),
    push: (message) => listener?.(message),
    listening: () => listener !== null,
  };
}

const capture = (bridge) => captureProcessSound({ bridge, Generator: FakeGenerator, AudioDataType: FakeAudioData });

describe('a screen share\'s sound recorded by the desktop app on Windows (processStreamSound.js)', () => {
  it('turns the app\'s PCM into an audio track, keeping time', async () => {
    const bridge = fakeBridge();
    const { track, stop } = await capture(bridge);
    expect(track.init).toEqual({ kind: 'audio' });
    bridge.push({ id: 7, data: new Uint8Array(4 * 480) });
    bridge.push({ id: 6, data: new Uint8Array(8) }); // an older recording's
    bridge.push({ id: 7, data: new Uint8Array(4 * 960) });
    expect(track.written.map((d) => [d.format, d.numberOfChannels, d.numberOfFrames, d.timestamp])).toEqual([
      ['s16', 2, 480, 0],
      ['s16', 2, 960, 10000],
    ]);
    stop();
    expect(bridge.stop).toHaveBeenCalled();
    expect(track.readyState).toBe('ended');
    expect(bridge.listening()).toBe(false);
  });

  it('ends when the recording ends by itself, or once the track is stopped', async () => {
    const bridge = fakeBridge();
    const { track } = await capture(bridge);
    bridge.push({ id: 7, data: null });
    expect(track.readyState).toBe('ended');
    expect(bridge.stop).toHaveBeenCalled();

    const other = fakeBridge();
    const second = await capture(other);
    second.track.stop(); // LiveKit unpublished it
    other.push({ id: 7, data: new Uint8Array(4) });
    expect(other.stop).toHaveBeenCalled();
    expect(second.track.written).toHaveLength(0);
  });

  it('fails with the app\'s code, leaving nothing running', async () => {
    const bridge = fakeBridge({ error: { code: 'unsupported', message: 'no' } });
    await expect(capture(bridge)).rejects.toMatchObject({ code: 'unsupported' });
    expect(FakeGenerator.last.readyState).toBe('ended');
    expect(bridge.listening()).toBe(false);
    await expect(captureProcessSound({ bridge: null, Generator: FakeGenerator, AudioDataType: FakeAudioData })).rejects.toMatchObject({ code: 'unsupported' });
  });
});
