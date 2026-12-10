// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

// A stand-in for Web Audio that records what's made and played.
let made;
function param() {
  return { value: 0, setValueAtTime: vi.fn(), linearRampToValueAtTime: vi.fn(), exponentialRampToValueAtTime: vi.fn() };
}
function node(kind, extra = {}) {
  const n = { kind, connect: vi.fn((to) => to), disconnect: vi.fn(), ...extra };
  made.push(n);
  return n;
}
class FakeAudioContext {
  constructor() {
    this.state = 'running';
    this.currentTime = 0;
    this.destination = { kind: 'destination' };
  }
  resume() { return Promise.resolve(); }
  createGain() { return node('gain', { gain: param() }); }
  createOscillator() { return node('oscillator', { frequency: param(), detune: param(), start: vi.fn(), stop: vi.fn() }); }
  createBiquadFilter() { return node('filter', { frequency: param(), Q: param() }); }
  createBufferSource() { return node('buffer', { start: vi.fn() }); }
  decodeAudioData() { return Promise.resolve({ decoded: true }); }
}

let sounds;
let soundList;
// Each test loads its own copy of the module: the listeners of the ones before are taken off.
let listening;
const stopListening = () => {
  for (const [target, args] of listening.splice(0)) target.removeEventListener(...args);
};
beforeEach(async () => {
  listening = [];
  for (const target of [window, document]) {
    const add = target.addEventListener;
    vi.spyOn(target, 'addEventListener').mockImplementation((...args) => {
      listening.push([target, args]);
      return add.apply(target, args);
    });
  }
  made = [];
  localStorage.clear();
  vi.stubGlobal('AudioContext', FakeAudioContext);
  vi.resetModules();
  soundList = await import('./soundList');
  sounds = await import('./sounds');
});
afterEach(() => {
  stopListening();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const oscillators = () => made.filter((n) => n.kind === 'oscillator');
const flush = () => new Promise((r) => setTimeout(r, 0));

describe('sounds', () => {
  it('plays a sound as its tone, at the chosen volume', async () => {
    sounds.setSoundVolume(0.5);
    sounds.playSound('mute');
    await flush();
    expect(oscillators()).toHaveLength(soundList.SOUNDS.mute.tone.notes.length);
    expect(oscillators()[0].start).toHaveBeenCalled();
    const out = made.find((n) => n.kind === 'gain');
    expect(out.gain.value).toBe(0.5);
    expect(out.connect).toHaveBeenCalledWith(expect.objectContaining({ kind: 'destination' }));
  });

  // No sound uses a file, detune or a filter today: a stand-in one tries them.
  const recorded = () => {
    soundList.SOUNDS.recorded = {
      labelKey: 'settings.sounds.message.label',
      file: '/sounds/recorded.mp3',
      fileVolume: 0.3,
      tone: { notes: [[0, 130.81, 0.9], [0, 261.63, 0.9]], volume: 0.035, wave: 'sawtooth', detune: 10, filter: { from: 7000, to: 700, length: 0.5, q: 2 } },
      minGap: 0,
    };
  };

  it('plays a sound\'s file turned down, every time', async () => {
    recorded();
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: true, arrayBuffer: async () => new ArrayBuffer(4) })));
    sounds.playSound('recorded');
    sounds.playSound('recorded');
    await flush();
    await flush();
    expect(fetch).toHaveBeenCalledWith('/sounds/recorded.mp3');
    const sources = made.filter((n) => n.kind === 'buffer');
    expect(sources).toHaveLength(2);
    const level = sources[0].connect.mock.calls[0][0];
    expect(level.gain.value).toBe(0.3);
    expect(oscillators()).toEqual([]);
  });

  it('falls back to its tone without the file: detuned pairs through a closing lowpass', async () => {
    recorded();
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: false, status: 404 })));
    sounds.playSound('recorded');
    await flush();
    await flush();
    const { notes, detune } = soundList.SOUNDS.recorded.tone;
    expect(oscillators()).toHaveLength(notes.length * 2);
    expect(oscillators().slice(0, 2).map((o) => o.detune.value)).toEqual([-detune, detune]);
    const filter = made.find((n) => n.kind === 'filter');
    expect(filter.type).toBe('lowpass');
    expect(filter.frequency.exponentialRampToValueAtTime).toHaveBeenCalled();
    expect(filter.connect).toHaveBeenCalledWith(expect.objectContaining({ kind: 'gain' }));
  });

  it('skips sounds turned off (and everything at volume 0), but previews them', async () => {
    sounds.setSoundEnabled('mute', false);
    sounds.playSound('mute');
    await flush();
    expect(made).toEqual([]);
    sounds.playSound('mute', { preview: true });
    await flush();
    expect(oscillators().length).toBeGreaterThan(0);

    made = [];
    sounds.setSoundEnabled('mute', true);
    sounds.setSoundVolume(0);
    sounds.playSound('unmute');
    await flush();
    expect(made).toEqual([]);
  });

  it('remembers the choices on this device', async () => {
    sounds.setSoundEnabled('message', false);
    sounds.setSoundVolume(0.3);
    vi.resetModules();
    const again = await import('./sounds');
    expect(again.getSoundPrefs()).toEqual({ volume: 0.3, off: ['message'] });
    expect(again.isSoundOn('message')).toBe(false);
    expect(again.isSoundOn('mute')).toBe(true);
  });

  it('dings once for a burst of messages', async () => {
    sounds.playSound('message');
    sounds.playSound('message');
    await flush();
    expect(oscillators()).toHaveLength(soundList.SOUNDS.message.tone.notes.length);
  });

  it('loops a ring until stopped, then cuts it off', async () => {
    vi.useFakeTimers();
    sounds.startLoop('incomingRing');
    const perRing = soundList.SOUNDS.incomingRing.tone.notes.length;
    await vi.advanceTimersByTimeAsync(0);
    expect(oscillators()).toHaveLength(perRing);
    await vi.advanceTimersByTimeAsync(soundList.SOUNDS.incomingRing.every);
    expect(oscillators()).toHaveLength(perRing * 2);
    const out = made.find((n) => n.kind === 'gain');
    sounds.stopLoop();
    expect(out.disconnect).toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(10000);
    expect(oscillators()).toHaveLength(perRing * 2);
  });

  it('plays a sound file when one is given, and falls back to the tone without it', async () => {
    soundList.SOUNDS.mute.file = '/sounds/mute.ogg';
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: true, arrayBuffer: async () => new ArrayBuffer(4) })));
    sounds.playSound('mute');
    await flush();
    await flush();
    expect(made.filter((n) => n.kind === 'buffer')).toHaveLength(1);
    expect(oscillators()).toEqual([]);

    soundList.SOUNDS.unmute.file = '/sounds/missing.ogg';
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: false, status: 404 })));
    sounds.playSound('unmute');
    await flush();
    await flush();
    expect(oscillators()).toHaveLength(soundList.SOUNDS.unmute.tone.notes.length);
  });

  it('plays the message sound in front, and behind other windows once its audio has started', async () => {
    const focus = vi.spyOn(document, 'hasFocus').mockReturnValue(false);
    // Nothing has started the audio yet: the system notification makes the sound.
    expect(sounds.handlesMessageSound()).toBe(false);
    sounds.playMessageSound();
    await flush();
    expect(made).toEqual([]);
    focus.mockReturnValue(true);
    sounds.playMessageSound();
    await flush();
    expect(oscillators().length).toBeGreaterThan(0);
    // The audio is running now: in the background too.
    focus.mockReturnValue(false);
    expect(sounds.handlesMessageSound()).toBe(true);
  });

  it('leaves the sound to the notification on a phone when not in front', async () => {
    Object.defineProperty(navigator, 'userAgentData', { value: { mobile: true }, configurable: true });
    try {
      const focus = vi.spyOn(document, 'hasFocus').mockReturnValue(true);
      sounds.playMessageSound();
      await flush();
      expect(oscillators().length).toBeGreaterThan(0);
      focus.mockReturnValue(false);
      expect(sounds.handlesMessageSound()).toBe(false);
    } finally {
      delete navigator.userAgentData;
    }
  });

  describe('on an iPhone', () => {
    let contexts;
    let activation;
    beforeEach(async () => {
      vi.useFakeTimers();
      stopListening(); // the copy loaded above isn't an iPhone's
      contexts = [];
      activation = { isActive: false };
      vi.stubGlobal('navigator', { userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X)', maxTouchPoints: 5, userActivation: activation });
      vi.stubGlobal('AudioContext', class extends FakeAudioContext {
        constructor() {
          super();
          this.state = 'suspended';
          contexts.push(this);
        }
        async resume() { this.state = 'running'; }
        async suspend() { this.state = 'suspended'; }
      });
      vi.resetModules();
      sounds = await import('./sounds');
    });
    const tap = () => {
      activation.isActive = true;
      window.dispatchEvent(new Event('pointerdown'));
    };

    it('starts no audio for a tap, only for a sound, and lets it go afterwards', async () => {
      tap();
      expect(contexts).toEqual([]);
      sounds.playSound('mute');
      await vi.advanceTimersByTimeAsync(1000);
      expect(contexts[0].state).toBe('running');
      await vi.advanceTimersByTimeAsync(5000);
      expect(contexts[0].state).toBe('suspended');
      // Later sounds don't need a tap.
      activation.isActive = false;
      sounds.playSound('userJoin');
      await vi.advanceTimersByTimeAsync(0);
      expect(contexts).toHaveLength(1);
      expect(contexts[0].state).toBe('running');
    });

    it('lets the audio go as soon as the app is hidden', async () => {
      tap();
      sounds.prepareSounds();
      await vi.advanceTimersByTimeAsync(0);
      expect(contexts[0].state).toBe('running');
      const visibility = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
      document.dispatchEvent(new Event('visibilitychange'));
      visibility.mockRestore();
      expect(contexts[0].state).toBe('suspended');
    });

    it('skips sounds before a tap; a ring starts sounding once there is one', async () => {
      sounds.playSound('userJoin');
      sounds.startLoop('incomingRing');
      await vi.advanceTimersByTimeAsync(0);
      expect(made).toEqual([]);
      tap();
      await vi.advanceTimersByTimeAsync(soundList.SOUNDS.incomingRing.every);
      expect(oscillators()).toHaveLength(soundList.SOUNDS.incomingRing.tone.notes.length);
      sounds.stopLoop();
    });

    it('leaves the Message sound to the notification, unless it is turned off', () => {
      vi.spyOn(document, 'hasFocus').mockReturnValue(true);
      tap();
      expect(sounds.handlesMessageSound()).toBe(false);
      sounds.playMessageSound();
      expect(contexts).toEqual([]);
      sounds.setSoundEnabled('message', false);
      expect(sounds.handlesMessageSound()).toBe(true);
    });
  });

  it('dings once for several tabs', async () => {
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    const held = new Set();
    const request = vi.fn(async (name, options, callback) => {
      if (held.has(name)) return callback(null);
      held.add(name);
      return callback({ name });
    });
    Object.defineProperty(navigator, 'locks', { value: { request }, configurable: true });
    try {
      sounds.playMessageSound();
      // Another tab (its own module, so its own minGap) while the first holds the lock.
      vi.resetModules();
      (await import('./sounds')).playMessageSound();
      await flush();
      expect(request).toHaveBeenCalledTimes(2);
      expect(oscillators()).toHaveLength(soundList.SOUNDS.message.tone.notes.length);
    } finally {
      delete navigator.locks;
    }
  });

  it('tells the service worker whether it plays the sound', async () => {
    const target = new EventTarget();
    Object.defineProperty(navigator, 'serviceWorker', { value: target, configurable: true });
    try {
      vi.resetModules();
      await import('./sounds');
      vi.spyOn(document, 'hasFocus').mockReturnValue(true);
      const port = { postMessage: vi.fn() };
      const event = new MessageEvent('message', { data: { action: 'handles-message-sound' } });
      Object.defineProperty(event, 'ports', { value: [port] });
      target.dispatchEvent(event);
      expect(port.postMessage).toHaveBeenCalledWith(true);
    } finally {
      delete navigator.serviceWorker;
    }
  });
});
