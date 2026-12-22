// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterAll } from 'vitest';

// A stand-in for livekit-client, as far as mute and deafen go. Its microphone behaves like
// LiveKit's: turning it on the first time captures and publishes (which takes a while, here
// until `capture.resolve()`), and isMicrophoneEnabled is false until that's done.
const lk = vi.hoisted(() => {
  const state = { room: null, capture: null, contexts: [], permissions: undefined, screenShares: [] };
  const deferred = () => {
    let resolve;
    const promise = new Promise((r) => { resolve = r; });
    return { promise, resolve };
  };
  class LocalMic {
    constructor() {
      this.isMuted = false;
      this.raw = { enabled: true, stopped: false };
      this.processor = null;
      const parameters = { encodings: [{ maxBitrate: undefined }] };
      this.sender = {
        getParameters: () => structuredClone(parameters),
        setParameters: async (p) => { parameters.encodings = p.encodings; },
      };
    }
    get mediaStreamTrack() { return this.processor?.processedTrack ?? this.raw; }
    getProcessor() { return this.processor; }
    async setProcessor(processor) {
      this.processor = processor;
      processor.processedTrack = { enabled: true };
    }
    async mute() {
      this.isMuted = true;
      this.raw.stopped = true;
      this.raw.enabled = false;
    }
    async unmute() {
      if (!this.isMuted) return;
      this.raw = { enabled: true, stopped: false };
      if (this.processor) this.processor.processedTrack = { enabled: true };
      this.isMuted = false;
    }
    async restartTrack() {
      this.raw = { enabled: !this.isMuted, stopped: false };
      if (this.processor) this.processor.processedTrack = { enabled: true };
    }
  }
  // The camera: restarting it on another camera (switchCamera) fails while `state.cameraFails`.
  class LocalCamera {
    constructor(options) {
      this.options = options;
      this.restarts = [];
      this.isMuted = false;
    }
    async mute() { this.isMuted = true; }
    async unmute() {
      if (state.cameraFails) throw Object.assign(new Error('busy'), { name: 'NotReadableError' });
      this.isMuted = false;
    }
    get mediaStreamTrack() { return { getSettings: () => ({ facingMode: this.options.facingMode }) }; }
    async restartTrack(options) {
      this.restarts.push(options);
      if (state.cameraFails) throw Object.assign(new Error('busy'), { name: 'NotReadableError' });
      this.options = options;
    }
  }
  // The screen share's video as LiveKit publishes it: a window's capture, then whatever
  // replaceTrack swaps in; its sender holds LiveKit's two simulcast layers.
  class LocalScreen {
    constructor() {
      this.mediaStreamTrack = { contentHint: 'motion', stopped: false, stop() { this.stopped = true; } };
      this.windowTrack = this.mediaStreamTrack;
      this.replaced = [];
      this.parameters = { encodings: [{ rid: 'f', scaleResolutionDownBy: 1 }, { rid: 'h', scaleResolutionDownBy: 2 }] };
      this.sender = {
        getParameters: () => structuredClone(this.parameters),
        setParameters: async (params) => { this.parameters = params; },
      };
    }
    async replaceTrack(track, userProvided) {
      this.replaced.push({ track, userProvided });
      this.mediaStreamTrack = track;
    }
  }
  class LocalParticipant {
    constructor() {
      this.identity = '1';
      this.permissions = state.permissions;
      this.mic = null;
      this.pending = null;
      this.isScreenShareEnabled = false;
    }
    get isMicrophoneEnabled() { return Boolean(this.mic && !this.mic.isMuted); }
    getTrackPublication(source) {
      if (source === 'camera') return this.camera ? { track: this.camera, isMuted: this.camera.isMuted } : undefined;
      if (source === 'screen_share') return this.screen ? { track: this.screen } : undefined;
      if (source !== 'microphone' || !this.mic) return undefined;
      const track = this.mic;
      return { track, audioTrack: track, get isMuted() { return track.isMuted; } };
    }
    async setMicrophoneEnabled(enabled) {
      if (enabled) {
        if (this.mic) await this.mic.unmute();
        else if (this.pending) await this.pending;
        else {
          this.pending = state.capture.promise.then(() => { this.mic = new LocalMic(); this.pending = null; });
          await this.pending;
        }
        return this.getTrackPublication('microphone');
      }
      if (!this.mic && this.pending) await this.pending;
      await this.mic?.mute();
      return this.getTrackPublication('microphone');
    }
    async publishTrack(track, options) {
      state.published = [...(state.published ?? []), { track, options }];
    }
    async unpublishTrack(track) {
      if (track === this.mic) this.mic = null;
      if (track === this.camera) this.camera = null;
    }
    async setCameraEnabled(enabled, options) {
      this.camera = enabled ? new LocalCamera(options) : null;
    }
    async setScreenShareEnabled(enabled, capture, publish) {
      state.screenShares.push({ enabled, capture, publish });
      this.isScreenShareEnabled = enabled;
      this.screen = enabled ? new LocalScreen() : null;
    }
  }
  // LiveKit's remote audio: its volume is a gain it rebuilds now and then (a second element,
  // a new AudioContext), re-applying the last volume only if it isn't 0.
  class RemoteAudioTrack {
    constructor() {
      this.kind = 'audio';
      this.attachedElements = [];
      this.plugins = [];
      this.elementVolume = undefined;
      this.liveKitGain = 1;
      this.mediaStreamTrack = {};
    }
    setWebAudioPlugins(nodes) { this.plugins = nodes; }
    setVolume(volume) {
      this.liveKitGain = volume;
      for (const element of this.attachedElements) element.volume = Math.min(1, volume);
      this.elementVolume = volume;
    }
    attach() {
      const element = document.createElement('audio');
      this.attachedElements.push(element);
      return element;
    }
    detach() { return this.attachedElements.splice(0); }
    rebuildGraph() { this.liveKitGain = this.elementVolume ? this.elementVolume : 1; }
    // What reaches the speakers, as a factor of the voice.
    get heardAt() {
      return this.plugins.reduce((level, node) => level * node.gain.value, 1) * this.liveKitGain;
    }
  }
  class Room {
    constructor(options) {
      this.options = options;
      this.handlers = {};
      this.localParticipant = new LocalParticipant();
      this.remoteParticipants = new Map();
      this.canPlaybackAudio = true;
      state.room = this;
    }
    on(event, handler) {
      this.handlers[event] = handler;
      return this;
    }
    emit(event, ...args) { this.handlers[event]?.(...args); }
    async connect() {}
    async setE2EEEnabled() {}
    async startAudio() {}
    async disconnect() {}
    removeAllListeners() {}
    async switchActiveDevice() {}
  }
  const RoomEvent = new Proxy({}, { get: (_, name) => name });
  return {
    state,
    deferred,
    RemoteAudioTrack,
    LocalCamera,
    module: {
      Room,
      RoomEvent,
      Track: {
        Source: { Microphone: 'microphone', Camera: 'camera', ScreenShare: 'screen_share', ScreenShareAudio: 'screen_share_audio' },
        Kind: { Audio: 'audio', Video: 'video' },
      },
      VideoQuality: { LOW: 0, MEDIUM: 1, HIGH: 2 },
      isE2EESupported: () => true,
      ExternalE2EEKeyProvider: class { async setKey() {} },
    },
  };
});

vi.mock('livekit-client', () => lk.module);
vi.mock('../services/voiceService', () => ({
  fetchVoiceToken: vi.fn(async () => ({ url: 'wss://lk', token: 'token' })),
  saveVoiceState: vi.fn(async () => {}),
  saveWatching: vi.fn(async () => {}),
  leaveVoiceChannel: vi.fn(async () => {}),
}));
vi.mock('../sounds/sounds', () => ({ playSound: vi.fn(), prepareSounds: vi.fn() }));
// The server's guild events (onGuildEvent), sent by the tests.
const guildEvents = vi.hoisted(() => ({ listeners: [] }));
vi.mock('../utils/ws-client', () => ({ onGuildEvent: (cb) => guildEvents.listeners.push(cb) }));
const sendGuildEvent = (event) => guildEvents.listeners.forEach((cb) => cb(event));
// A phone (isMobileDevice) while `device.mobile`, the Android app (isAndroidApp) while
// `device.androidApp`; the screen kept on (keepScreenOn) while `device.screenOn`.
const device = vi.hoisted(() => ({ mobile: false, androidApp: false, screenOn: false, holdsMic: false, micHeld: false }));
vi.mock('../utils/android', async (importOriginal) => ({
  ...(await importOriginal()),
  isAndroidApp: () => device.androidApp,
}));
vi.mock('../utils/presence', async (importOriginal) => ({
  ...(await importOriginal()),
  isMobileDevice: () => device.mobile,
}));
vi.mock('../utils/keepScreenOn', () => ({
  keepScreenOn: () => {
    device.screenOn = true;
    return () => { device.screenOn = false; };
  },
}));
// The microphone held while muted (holdMicrophone.js): an Android phone browser while
// `device.holdsMic`; `device.micHeld` is whether it's held now.
vi.mock('./holdMicrophone', () => ({
  holdsMicrophoneWhileMuted: () => device.holdsMic,
  holdMicrophone: (on) => { device.micHeld = on; },
}));
vi.mock('./noise/noiseStages', () => ({ VOICE_SAMPLE_RATE: 48000, voiceProcessingStage: vi.fn() }));
// Game capture's frames (gameCapture.js): what startGameFrames does is up to each test.
const gameFrames = vi.hoisted(() => ({ start: null }));
vi.mock('./gameCapture', async (importOriginal) => ({
  ...(await importOriginal()),
  startGameFrames: (...args) => gameFrames.start(...args),
}));
// The desktop app's own recording of a share's sound on Windows (processStreamSound.js).
const processSound = vi.hoisted(() => ({ capture: null }));
vi.mock('./processStreamSound', () => ({ captureProcessSound: (...args) => processSound.capture(...args) }));
vi.mock('./speaking', () => ({
  createSpeakingMeters: () => ({ add() {}, remove() {}, destroy() {} }),
  whoIsSpeaking: () => [],
}));

// Others' voices through Web Audio (`playback`): an AudioContext whose gains are plain values.
class FakeAudioContext {
  constructor() {
    this.state = 'running';
    lk.state.contexts.push(this);
  }
  createGain() {
    return { gain: { value: 1, cancelScheduledValues() {}, setTargetAtTime() {} } };
  }
  async resume() {}
  async close() { this.state = 'closed'; }
}
FakeAudioContext.prototype.setSinkId = async () => {};
globalThis.AudioContext = FakeAudioContext;

const voice = await import('./voiceClient');
const { setStreamVolume, setUserVolume } = await import('./userVolumes');

// The page shown or hidden (a phone's screen off, another app in front).
let hidden = false;
Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => (hidden ? 'hidden' : 'visible') });
Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden });
async function setHidden(value) {
  hidden = value;
  document.dispatchEvent(new Event('visibilitychange'));
  await new Promise((resolve) => { setTimeout(resolve, 0); });
}

const flush = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
};

// What our microphone sends: nothing unless there's a track that's on, not stopped.
const sending = () => {
  const mic = lk.state.room.localParticipant.mic;
  if (!mic || mic.isMuted) return false;
  return mic.mediaStreamTrack.enabled !== false && !mic.raw.stopped;
};

async function joinMuted() {
  lk.state.capture = lk.deferred();
  voice.setSelfDeaf(false);
  voice.setSelfMute(true);
  await voice.joinVoice(1, 2);
  expect(voice.getVoiceSnapshot().status).toBe('connected');
}

describe('voiceClient mute and deafen', () => {
  beforeEach(async () => {
    await voice.leaveVoice();
  });

  it('a mute while the microphone is still being captured is never lost', async () => {
    await joinMuted();
    voice.setSelfMute(false);
    await flush();
    voice.setSelfMute(true);
    lk.state.capture.resolve();
    await flush();
    expect(voice.getVoiceSnapshot().selfMute).toBe(true);
    expect(sending()).toBe(false);
  });

  it('deafening while the microphone is still being captured keeps it off', async () => {
    await joinMuted();
    voice.setSelfMute(false);
    await flush();
    voice.setSelfDeaf(true);
    lk.state.capture.resolve();
    await flush();
    expect(sending()).toBe(false);
  });

  it('mute and unmute quickly in turn end in the last one', async () => {
    await joinMuted();
    voice.setSelfMute(false);
    voice.setSelfMute(true);
    voice.setSelfMute(false);
    lk.state.capture.resolve();
    await flush();
    expect(sending()).toBe(true);
    voice.setSelfMute(true);
    voice.setSelfMute(false);
    voice.setSelfMute(true);
    await flush();
    expect(sending()).toBe(false);
    voice.setSelfMute(false);
    await flush();
    expect(sending()).toBe(true);
  });

  it('the mic test mutes and deafens until it ends, then puts both back', async () => {
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    voice.setSelfMute(false);
    voice.setSelfDeaf(false);
    await voice.joinVoice(1, 2);
    await flush();
    expect(sending()).toBe(true);

    voice.setMicTesting(true);
    await flush();
    expect(voice.getVoiceSnapshot()).toMatchObject({ selfMute: true, selfDeaf: true, micTesting: true });
    expect(sending()).toBe(false);
    // Remembered as before the test, and the buttons can't let go of it.
    expect(JSON.parse(localStorage.getItem('voicePrefs'))).toEqual({ selfMute: false, selfDeaf: false });
    voice.setSelfDeaf(false);
    voice.setSelfMute(false);
    await flush();
    expect(sending()).toBe(false);

    voice.setMicTesting(false);
    await flush();
    expect(voice.getVoiceSnapshot()).toMatchObject({ selfMute: false, selfDeaf: false, micTesting: false });
    expect(sending()).toBe(true);
  });

  it('after the mic test, someone already muted stays muted', async () => {
    voice.setSelfDeaf(false);
    voice.setSelfMute(true);
    voice.setMicTesting(true);
    voice.setMicTesting(false);
    expect(voice.getVoiceSnapshot()).toMatchObject({ selfMute: true, selfDeaf: false });
  });

  it('deafened, a voice stays silent when LiveKit rebuilds its audio', async () => {
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    voice.setSelfMute(false);
    voice.setSelfDeaf(false);
    await voice.joinVoice(1, 2);
    const room = lk.state.room;
    const track = new lk.RemoteAudioTrack();
    const publication = { source: 'microphone', track, setSubscribed() {} };
    const participant = {
      identity: '7',
      isMicrophoneEnabled: true,
      trackPublications: new Map([['a', publication]]),
      audioTrackPublications: new Map([['a', publication]]),
      getTrackPublication: () => undefined,
    };
    room.remoteParticipants.set('7', participant);
    room.emit('TrackSubscribed', track, publication, participant);
    expect(track.heardAt).toBe(1);

    voice.setSelfDeaf(true);
    expect(track.heardAt).toBe(0);
    track.rebuildGraph();
    expect(track.heardAt).toBe(0);

    voice.setSelfDeaf(false);
    expect(track.heardAt).toBe(1);
  });

  it('a stream’s sound follows the stream’s volume, the microphone the person’s', async () => {
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    voice.setSelfMute(false);
    voice.setSelfDeaf(false);
    await voice.joinVoice(1, 2);
    const room = lk.state.room;
    const mic = new lk.RemoteAudioTrack();
    const sound = new lk.RemoteAudioTrack();
    const micPublication = { source: 'microphone', track: mic, setSubscribed() {} };
    const soundPublication = { source: 'screen_share_audio', track: sound, setSubscribed() {} };
    const participant = {
      identity: '8',
      isMicrophoneEnabled: true,
      trackPublications: new Map([['a', micPublication], ['b', soundPublication]]),
      audioTrackPublications: new Map([['a', micPublication], ['b', soundPublication]]),
      getTrackPublication: () => undefined,
    };
    room.remoteParticipants.set('8', participant);
    room.emit('TrackSubscribed', mic, micPublication, participant);
    room.emit('TrackSubscribed', sound, soundPublication, participant);

    setStreamVolume('8', 0.25);
    expect(sound.heardAt).toBe(0.25);
    expect(mic.heardAt).toBe(1);
    setUserVolume('8', 1.5);
    expect(mic.heardAt).toBe(1.5);
    expect(sound.heardAt).toBe(0.25);
    setStreamVolume('8', 1);
    setUserVolume('8', 1);
  });

  it('without Web Audio, a stream at 0 has its element muted', async () => {
    vi.stubGlobal('AudioContext', undefined);
    try {
      lk.state.capture = lk.deferred();
      lk.state.capture.resolve();
      voice.setSelfDeaf(false);
      await voice.joinVoice(1, 2);
      const room = lk.state.room;
      const track = new lk.RemoteAudioTrack();
      const publication = { source: 'screen_share_audio', track, setSubscribed() {} };
      const participant = {
        identity: '8',
        trackPublications: new Map([['b', publication]]),
        audioTrackPublications: new Map([['b', publication]]),
        getTrackPublication: () => undefined,
      };
      room.remoteParticipants.set('8', participant);
      room.emit('TrackSubscribed', track, publication, participant);
      const [element] = track.attachedElements;
      expect(element.muted).toBe(false);
      setStreamVolume('8', 0);
      expect(element.muted).toBe(true);
      setStreamVolume('8', 1);
      expect(element.muted).toBe(false);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('starts an interrupted audio context again when the page is back', async () => {
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    await voice.joinVoice(1, 2);
    const context = lk.state.contexts.at(-1);
    context.state = 'interrupted';
    const resume = vi.spyOn(context, 'resume');
    await setHidden(true);
    expect(resume).not.toHaveBeenCalled();
    await setHidden(false);
    expect(resume).toHaveBeenCalled();
  });
});

describe('voiceClient channel settings', () => {
  beforeEach(async () => {
    await voice.leaveVoice();
  });

  it('sends the microphone at the channel\'s bitrate, and follows a change', async () => {
    const { fetchVoiceToken } = await import('../services/voiceService');
    fetchVoiceToken.mockResolvedValueOnce({ url: 'wss://lk', token: 'token', bitrate: 96000 });
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    voice.setSelfMute(false);
    voice.setSelfDeaf(false);
    await voice.joinVoice(1, 2);
    await flush();
    expect(lk.state.room.options.publishDefaults.audioPreset).toEqual({ maxBitrate: 96000 });

    const mic = lk.state.room.localParticipant.mic;
    sendGuildEvent({ type: 'guild_voice_channel', guildId: 1, channelId: 2, bitrate: 256000, moved: false });
    await flush();
    expect(mic.sender.getParameters().encodings[0].maxBitrate).toBe(256000);
    expect(lk.state.room.options.publishDefaults.audioPreset).toEqual({ maxBitrate: 256000 });
    // Another channel's change isn't ours.
    sendGuildEvent({ type: 'guild_voice_channel', guildId: 1, channelId: 3, bitrate: 8000, moved: false });
    await flush();
    expect(mic.sender.getParameters().encodings[0].maxBitrate).toBe(256000);
  });

  it('joins the channel again (a new token, another server) when it moves to another region', async () => {
    const { fetchVoiceToken } = await import('../services/voiceService');
    await voice.joinVoice(1, 2);
    await flush();
    const before = lk.state.room;
    const asked = fetchVoiceToken.mock.calls.length;
    fetchVoiceToken.mockResolvedValueOnce({ url: 'wss://elsewhere', token: 'token-2', bitrate: 64000 });
    sendGuildEvent({ type: 'guild_voice_channel', guildId: 1, channelId: 2, bitrate: 64000, moved: true });
    await new Promise((resolve) => { setTimeout(resolve, 10); });
    await flush();
    expect(fetchVoiceToken.mock.calls.length).toBe(asked + 1);
    expect(lk.state.room).not.toBe(before);
    expect(voice.getVoiceSnapshot()).toMatchObject({ status: 'connected', channelId: 2 });
  });

  it('joins the channel an administrator moved it to, only from the channel it was in', async () => {
    const { fetchVoiceToken } = await import('../services/voiceService');
    await voice.joinVoice(1, 2);
    await flush();
    const asked = fetchVoiceToken.mock.calls.length;
    // For another device of ours (in another channel): nothing happens here.
    sendGuildEvent({ type: 'guild_voice_move', guildId: 1, fromChannelId: 9, channelId: 3 });
    await flush();
    expect(fetchVoiceToken.mock.calls.length).toBe(asked);

    sendGuildEvent({ type: 'guild_voice_move', guildId: 1, fromChannelId: 2, channelId: 3 });
    await new Promise((resolve) => { setTimeout(resolve, 10); });
    await flush();
    expect(fetchVoiceToken.mock.calls.length).toBe(asked + 1);
    expect(fetchVoiceToken.mock.calls.at(-1).slice(0, 2)).toEqual([1, 3]);
    expect(voice.getVoiceSnapshot()).toMatchObject({ status: 'connected', guildId: 1, channelId: 3 });
  });
});

describe('voiceClient speakers', () => {
  const sinks = [];
  const realSetSinkId = FakeAudioContext.prototype.setSinkId;
  beforeEach(async () => {
    await voice.leaveVoice();
    sinks.length = 0;
    FakeAudioContext.prototype.setSinkId = async function setSinkId(id) { sinks.push(id); };
  });
  afterAll(() => {
    FakeAudioContext.prototype.setSinkId = realSetSinkId;
  });

  it('keeps voices on the system default, whatever device LiveKit resolves it to', async () => {
    const { setAudioSettings } = await import('./audioSettings');
    setAudioSettings({ outputDeviceId: '' });
    await voice.joinVoice(1, 2);
    await flush();
    // Given "default", LiveKit would pin the device that's the default now.
    expect(lk.state.room.options.audioOutput).toBeUndefined();
    const context = lk.state.room.options.webAudioMix.audioContext;
    // LiveKit choosing a concrete device (its "default", normalised) leaves it on the default.
    await context.setSinkId('speakers-id');
    expect(sinks).toEqual(['']);
  });

  it('plays on the chosen speakers, and goes back to the default when that is chosen', async () => {
    const { setAudioSettings } = await import('./audioSettings');
    setAudioSettings({ outputDeviceId: 'headphones-id' });
    await voice.joinVoice(1, 2);
    await flush();
    expect(lk.state.room.options.audioOutput).toEqual({ deviceId: 'headphones-id' });
    const context = lk.state.room.options.webAudioMix.audioContext;
    expect(sinks).toEqual(['headphones-id']);
    setAudioSettings({ outputDeviceId: '' });
    await context.setSinkId('speakers-id');
    expect(sinks.at(-1)).toBe('');
  });
});

describe('voiceClient screen share quality', () => {
  beforeEach(async () => {
    await voice.leaveVoice();
    lk.state.screenShares = [];
  });

  it('shares at this device\'s quality, brought down to the server\'s cap', async () => {
    const { setStreamSettings } = await import('./streamSettings');
    const { fetchVoiceToken } = await import('../services/voiceService');
    fetchVoiceToken.mockResolvedValueOnce({ url: 'wss://lk', token: 'token', streamLimit: { resolution: '1080', frameRate: 30 } });
    lk.state.permissions = { canPublish: true, canPublishSources: [2, 3] };
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    try {
      await voice.joinVoice(1, 2);
      await flush();
      expect(voice.getVoiceSnapshot()).toMatchObject({ canStream: true, streamLimit: { resolution: '1080', frameRate: 30 } });
      setStreamSettings({ resolution: 'source', frameRate: 60 });
      await voice.startScreenShare();
      const [share] = lk.state.screenShares;
      expect(share.capture).toMatchObject({
        video: { width: { max: 1920 }, height: { max: 1080 }, frameRate: { ideal: 30, max: 30 } },
        contentHint: 'motion',
      });
      expect(share.publish).toEqual({ screenShareEncoding: { maxBitrate: 4_500_000, maxFramerate: 30 } });
    } finally {
      lk.state.permissions = undefined;
      setStreamSettings({ resolution: '1080', frameRate: 15 });
    }
  });

  it('on Windows, shares the sound the app records itself, never getDisplayMedia\'s', async () => {
    lk.state.permissions = { canPublish: true, canPublishSources: [2, 3] };
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    lk.state.published = [];
    const sound = { track: { kind: 'audio' }, stop: vi.fn() };
    processSound.capture = vi.fn(async () => sound);
    try {
      await voice.joinVoice(1, 2);
      await flush();
      await voice.startScreenShare({ audio: true, soundFrom: 'process' });
      expect(lk.state.screenShares.at(-1).capture.audio).toBe(false);
      expect(lk.state.published).toEqual([{ track: sound.track, options: expect.objectContaining({ source: 'screen_share_audio' }) }]);
      // Leaving ends the recording.
      await voice.leaveVoice();
      expect(sound.stop).toHaveBeenCalled();

      // It failing leaves the screen shared, silent, and says so.
      processSound.capture = vi.fn(async () => { throw Object.assign(new Error('no'), { code: 'unsupported' }); });
      lk.state.published = [];
      await voice.joinVoice(1, 2);
      await flush();
      await voice.startScreenShare({ audio: true, soundFrom: 'process' });
      expect(lk.state.published).toEqual([]);
      expect(voice.getVoiceSnapshot().streamError).toBeTruthy();
      expect(lk.state.screenShares.at(-1).enabled).toBe(true);
    } finally {
      lk.state.permissions = undefined;
      lk.state.published = undefined;
      await voice.leaveVoice();
    }
  });

  it('shares a game: its window first, then its own frames swapped in at the chosen resolution', async () => {
    const { setStreamSettings } = await import('./streamSettings');
    lk.state.permissions = { canPublish: true, canPublishSources: [2, 3] };
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    const game = { track: { kind: 'video', contentHint: '' }, width: 3840, height: 2160, stop: vi.fn(), setFrameRate: vi.fn() };
    let ends;
    gameFrames.start = vi.fn(async (bridge, options) => {
      ends = options;
      return game;
    });
    try {
      setStreamSettings({ resolution: '1080', frameRate: 60 });
      await voice.joinVoice(1, 2);
      await flush();
      await voice.startScreenShare({ game: { hwnd: '4242' } });
      await flush();
      expect(gameFrames.start).toHaveBeenCalledWith(undefined, expect.objectContaining({ hwnd: '4242', fps: 60 }));
      const screen = lk.state.room.localParticipant.screen;
      expect(screen.replaced).toEqual([{ track: game.track, userProvided: true }]);
      expect(screen.windowTrack.stopped).toBe(true);
      expect(game.track.contentHint).toBe('motion');
      // 2160p frames, 1080p chosen: both layers twice as small as LiveKit set them.
      expect(screen.parameters.encodings.map((e) => e.scaleResolutionDownBy)).toEqual([2, 4]);
      // The game resized to 1440p: scaled from LiveKit's layers again, not from the last ones.
      await ends.onResize({ width: 2560, height: 1440 });
      await flush();
      expect(screen.parameters.encodings.map((e) => e.scaleResolutionDownBy)).toEqual([1440 / 1080, 2880 / 1080]);
      // The game closing ends the share.
      ends.onEnd({ reason: 'game_closed' });
      await flush();
      expect(lk.state.screenShares.at(-1).enabled).toBe(false);
      expect(voice.getVoiceSnapshot().streamError).toBeNull();
    } finally {
      lk.state.permissions = undefined;
      setStreamSettings({ resolution: '1080', frameRate: 15 });
    }
  });

  it('keeps sharing the window, and says why, when the game can\'t be captured', async () => {
    lk.state.permissions = { canPublish: true, canPublishSources: [2, 3] };
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    gameFrames.start = vi.fn(async () => { throw { code: 'hook_not_loaded', message: 'anti-cheat' }; });
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    try {
      await voice.joinVoice(1, 2);
      await flush();
      await voice.startScreenShare({ game: { hwnd: '4242' } });
      await flush();
      const screen = lk.state.room.localParticipant.screen;
      expect(screen.replaced).toEqual([]);
      expect(screen.windowTrack.stopped).toBe(false);
      expect(lk.state.room.localParticipant.isScreenShareEnabled).toBe(true);
      expect(voice.getVoiceSnapshot().streamError).toMatch(/anti-cheat/);
    } finally {
      warn.mockRestore();
      lk.state.permissions = undefined;
    }
  });

  it('stops the game capture with the share, and drops one that comes too late', async () => {
    lk.state.permissions = { canPublish: true, canPublishSources: [2, 3] };
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    const game = { track: { kind: 'video' }, width: 1920, height: 1080, stop: vi.fn(), setFrameRate: vi.fn() };
    const late = lk.deferred();
    gameFrames.start = vi.fn(() => late.promise.then(() => game));
    try {
      await voice.joinVoice(1, 2);
      await flush();
      await voice.startScreenShare({ game: { hwnd: '4242' } });
      await voice.stopScreenShare();
      late.resolve();
      await flush();
      expect(game.stop).toHaveBeenCalled();

      const live = { ...game, stop: vi.fn() };
      gameFrames.start = vi.fn(async () => live);
      await voice.startScreenShare({ game: { hwnd: '4242' } });
      await flush();
      expect(lk.state.room.localParticipant.screen.replaced).toHaveLength(1);
      await voice.stopScreenShare();
      expect(live.stop).toHaveBeenCalled();
    } finally {
      lk.state.permissions = undefined;
    }
  });

  it("lists who's in the room, you first, as people come and go", async () => {
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    await voice.joinVoice(1, 2);
    const room = lk.state.room;
    expect(voice.getVoiceSnapshot().participants).toEqual(['1']);
    const participant = {
      identity: '9',
      isMicrophoneEnabled: false,
      trackPublications: new Map(),
      audioTrackPublications: new Map(),
      getTrackPublication: () => undefined,
    };
    room.remoteParticipants.set('9', participant);
    room.emit('ParticipantConnected', participant);
    expect(voice.getVoiceSnapshot()).toMatchObject({ participants: ['1', '9'], muted: ['9'] });
    room.remoteParticipants.delete('9');
    room.emit('ParticipantDisconnected', participant);
    expect(voice.getVoiceSnapshot().participants).toEqual(['1']);
    await voice.leaveVoice();
    expect(voice.getVoiceSnapshot().participants).toEqual([]);
  });

  it('says whose stream you watch, and lists the others watching each stream', async () => {
    const { saveWatching } = await import('../services/voiceService');
    saveWatching.mockClear();
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    await voice.joinVoice(1, 2);
    const room = lk.state.room;
    const person = (identity, attributes, sharing = false) => ({
      identity,
      name: `user${identity}`,
      attributes,
      isMicrophoneEnabled: true,
      trackPublications: new Map(),
      audioTrackPublications: new Map(),
      getTrackPublication: (source) => (sharing && source === 'screen_share' ? { source, setSubscribed() {} } : undefined),
    });
    room.remoteParticipants.set('7', person('7', {}, true));
    room.remoteParticipants.set('8', person('8', { watching: '7' }));
    // Watching someone who isn't live, or themselves: not counted.
    room.remoteParticipants.set('9', person('9', { watching: '5' }));
    room.emit('ParticipantConnected', room.remoteParticipants.get('9'));
    expect(voice.getVoiceSnapshot().watchers).toEqual({ 7: [{ id: '8', username: 'user8' }] });
    expect(saveWatching).not.toHaveBeenCalled();

    voice.watchStream('7');
    expect(saveWatching).toHaveBeenLastCalledWith(7);
    room.remoteParticipants.get('9').attributes = { watching: '7' };
    room.emit('ParticipantAttributesChanged', {}, room.remoteParticipants.get('9'));
    expect(voice.getVoiceSnapshot().watchers[7].map((w) => w.id)).toEqual(['8', '9']);

    voice.watchStream(null);
    expect(saveWatching).toHaveBeenLastCalledWith(null);
    expect(saveWatching).toHaveBeenCalledTimes(2);
    await voice.leaveVoice();
    expect(voice.getVoiceSnapshot().watchers).toEqual({});
  });

  it("in a call, never plays a track that isn't end-to-end encrypted, and ends the call", async () => {
    vi.stubGlobal('Worker', class { terminate() {} });
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    const onUnencrypted = vi.fn();
    await voice.joinCall({ callId: 'c1', url: 'wss://lk', token: 't', key: new Uint8Array(32), onUnencrypted });
    const room = lk.state.room;
    const person = (identity, publication) => ({
      identity,
      name: `user${identity}`,
      attributes: {},
      isMicrophoneEnabled: true,
      trackPublications: new Map([['mic', publication]]),
      audioTrackPublications: new Map([['mic', publication]]),
      getTrackPublication: () => undefined,
    });
    const encrypted = { source: 'microphone', isEncrypted: true, setSubscribed: vi.fn() };
    room.remoteParticipants.set('7', person('7', encrypted));
    room.emit('ParticipantConnected', room.remoteParticipants.get('7'));
    expect(encrypted.setSubscribed).toHaveBeenLastCalledWith(true);
    await Promise.resolve();
    expect(onUnencrypted).not.toHaveBeenCalled();

    const plain = { source: 'microphone', isEncrypted: false, setSubscribed: vi.fn() };
    room.remoteParticipants.set('8', person('8', plain));
    room.emit('ParticipantConnected', room.remoteParticipants.get('8'));
    expect(plain.setSubscribed).toHaveBeenLastCalledWith(false);
    // Even when LiveKit delivers it anyway: never attached.
    const track = new lk.RemoteAudioTrack();
    room.emit('TrackSubscribed', track, plain, room.remoteParticipants.get('8'));
    expect(track.attachedElements).toEqual([]);
    await Promise.resolve();
    expect(onUnencrypted).toHaveBeenCalledTimes(1);
    await voice.leaveVoice();
    vi.unstubAllGlobals();
  });

  it('asks for the copy of the watched stream that Stream quality picks', async () => {
    const { setStreamViewQuality } = await import('./streamViewSettings');
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    await voice.joinVoice(1, 2);
    const room = lk.state.room;
    const screen = { source: 'screen_share', setSubscribed: vi.fn(), setVideoQuality: vi.fn() };
    room.remoteParticipants.set('7', {
      identity: '7',
      name: 'user7',
      attributes: {},
      isMicrophoneEnabled: true,
      trackPublications: new Map([['TR_screen', screen]]),
      audioTrackPublications: new Map(),
      getTrackPublication: (source) => (source === 'screen_share' ? screen : undefined),
    });
    room.emit('ParticipantConnected', room.remoteParticipants.get('7'));
    expect(screen.setSubscribed).toHaveBeenLastCalledWith(false);
    expect(screen.setVideoQuality).not.toHaveBeenCalled();

    voice.watchStream('7');
    expect(screen.setSubscribed).toHaveBeenLastCalledWith(true);
    expect(screen.setVideoQuality).toHaveBeenLastCalledWith(2);
    setStreamViewQuality('low');
    expect(screen.setVideoQuality).toHaveBeenLastCalledWith(0);

    // Not watching: nothing asked of a stream we don't download.
    voice.watchStream(null);
    screen.setVideoQuality.mockClear();
    setStreamViewQuality('auto');
    expect(screen.setVideoQuality).not.toHaveBeenCalled();
    await voice.leaveVoice();
  });
});

describe('voiceClient camera', () => {
  beforeEach(async () => {
    await voice.leaveVoice();
    lk.state.cameraFails = false;
  });

  async function joinWithCamera() {
    lk.state.permissions = { canPublish: true, canPublishSources: [1, 2] };
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    try {
      await voice.joinVoice(1, 2);
    } finally {
      lk.state.permissions = undefined;
    }
    await voice.startCamera();
    expect(voice.getVoiceSnapshot()).toMatchObject({ cameraOn: true, cameraFacing: null });
    return lk.state.room.localParticipant;
  }

  it("switches a phone's camera between front and back, and keeps the choice until leaving", async () => {
    const me = await joinWithCamera();
    const camera = me.camera;
    await voice.switchCamera();
    expect(camera.restarts.at(-1)).toMatchObject({ facingMode: 'environment' });
    expect(voice.getVoiceSnapshot().cameraFacing).toBe('environment');
    await voice.switchCamera();
    expect(camera.restarts.at(-1)).toMatchObject({ facingMode: 'user' });
    await voice.switchCamera();
    // The same track throughout (not published again), and back on the same camera next time.
    expect(me.camera).toBe(camera);
    await voice.stopCamera();
    await voice.startCamera();
    expect(me.camera.options).toMatchObject({ facingMode: 'environment' });
    await voice.leaveVoice();
    expect(voice.getVoiceSnapshot().cameraFacing).toBe(null);
    const again = await joinWithCamera();
    expect(again.camera.options).toMatchObject({ facingMode: 'user' });
  });

  // Someone else whose camera is on (`publication.isMuted`: paused), who'll be asked for sizes.
  function joinedBy(id, room = lk.state.room) {
    const publication = { source: 'camera', isMuted: false, setSubscribed: vi.fn(), setVideoDimensions: vi.fn() };
    const participant = {
      identity: id,
      trackPublications: new Map([['cam', publication]]),
      getTrackPublication: (source) => (source === 'camera' ? participant.camera : undefined),
      camera: publication,
    };
    room.remoteParticipants.set(id, participant);
    room.emit('TrackPublished');
    return participant;
  }

  it('focuses a camera until it is turned off, or its owner leaves, but not while it is paused', async () => {
    await joinWithCamera();
    const room = lk.state.room;
    const bob = joinedBy('7');
    voice.focusCamera(7);
    expect(voice.getVoiceSnapshot().focusedCamera).toBe('7');
    bob.camera.isMuted = true;
    room.emit('TrackMuted');
    expect(voice.getVoiceSnapshot()).toMatchObject({ focusedCamera: '7' });
    expect(voice.getVoiceSnapshot().cameras).not.toContain('7');
    bob.camera = undefined;
    room.emit('TrackUnpublished');
    expect(voice.getVoiceSnapshot().focusedCamera).toBe(null);

    joinedBy('8');
    voice.focusCamera('8');
    room.remoteParticipants.delete('8');
    room.emit('ParticipantDisconnected');
    expect(voice.getVoiceSnapshot().focusedCamera).toBe(null);

    voice.focusCamera('1');
    expect(voice.getVoiceSnapshot().focusedCamera).toBe('1');
    await voice.stopCamera();
    expect(voice.getVoiceSnapshot().focusedCamera).toBe(null);
  });

  it('does not focus a camera that is not there, and forgets the focus on leaving', async () => {
    await joinWithCamera();
    voice.focusCamera('7');
    expect(voice.getVoiceSnapshot().focusedCamera).toBe(null);
    voice.focusCamera('1');
    await voice.leaveVoice();
    expect(voice.getVoiceSnapshot().focusedCamera).toBe(null);
  });

  it('keeps a watched stream through a focus, and watching one brings it back', async () => {
    await joinWithCamera();
    joinedBy('7');
    voice.watchStream('9');
    voice.focusCamera('7');
    expect(voice.getVoiceSnapshot()).toMatchObject({ watching: '9', focusedCamera: '7' });
    // Stopping the small one leaves the camera; watching it again takes the stage.
    voice.watchStream(null);
    expect(voice.getVoiceSnapshot()).toMatchObject({ watching: null, focusedCamera: '7' });
    voice.watchStream('9');
    expect(voice.getVoiceSnapshot()).toMatchObject({ watching: '9', focusedCamera: null });
    // Clicking the one already watched, with a camera focused.
    voice.focusCamera('7');
    voice.watchStream('9');
    expect(voice.getVoiceSnapshot()).toMatchObject({ watching: '9', focusedCamera: null });
  });

  it('keeps downloading a camera shown in a pop-out window while the page is hidden', async () => {
    await joinWithCamera();
    const bob = joinedBy('7');
    const onPage = document.createElement('video');
    const stop = voice.showCamera('7', onPage);
    expect(bob.camera.setSubscribed).toHaveBeenLastCalledWith(true);
    await setHidden(true);
    expect(bob.camera.setSubscribed).toHaveBeenLastCalledWith(false);
    const inWindow = {
      clientWidth: 0,
      clientHeight: 0,
      ownerDocument: { hidden: false, addEventListener: vi.fn(), removeEventListener: vi.fn() },
    };
    const stopWindow = voice.showCamera('7', inWindow);
    hidden = false;
    expect(bob.camera.setSubscribed).toHaveBeenLastCalledWith(true);
    expect(inWindow.ownerDocument.addEventListener).toHaveBeenCalledWith('visibilitychange', expect.any(Function));
    hidden = true;
    stopWindow();
    await new Promise((resolve) => { setTimeout(resolve, 350); });
    expect(bob.camera.setSubscribed).toHaveBeenLastCalledWith(false);
    expect(inWindow.ownerDocument.removeEventListener).toHaveBeenCalled();
    stop();
    hidden = false;
  });

  it('keeps a camera moving from one place to another subscribed, and lets go of one no longer shown', async () => {
    await joinWithCamera();
    const bob = joinedBy('7');
    const stopTile = voice.showCamera('7', document.createElement('video'));
    expect(bob.camera.setSubscribed).toHaveBeenLastCalledWith(true);
    bob.camera.setSubscribed.mockClear();
    stopTile();
    const stopStage = voice.showCamera('7', document.createElement('video'));
    await new Promise((resolve) => { setTimeout(resolve, 350); });
    expect(bob.camera.setSubscribed).not.toHaveBeenCalled();
    stopStage();
    await new Promise((resolve) => { setTimeout(resolve, 350); });
    expect(bob.camera.setSubscribed).toHaveBeenLastCalledWith(false);
  });

  it('never asks for more of a camera than 360p on Data saver', async () => {
    const { setStreamViewQuality } = await import('./streamViewSettings');
    await joinWithCamera();
    const bob = joinedBy('7');
    const element = document.createElement('video');
    Object.defineProperty(element, 'clientWidth', { value: 1280 });
    Object.defineProperty(element, 'clientHeight', { value: 720 });
    const stop = voice.showCamera('7', element);
    expect(bob.camera.setVideoDimensions).toHaveBeenLastCalledWith({ width: 1280, height: 720 });
    setStreamViewQuality('low');
    expect(bob.camera.setVideoDimensions).toHaveBeenLastCalledWith({ width: 640, height: 360 });
    setStreamViewQuality('auto');
    expect(bob.camera.setVideoDimensions).toHaveBeenLastCalledWith({ width: 1280, height: 720 });
    stop();
  });

  it("keeps the screen on while the camera is on and shown", async () => {
    // (The Android app: a phone browser keeps it on all the time in voice.)
    device.mobile = true;
    device.androidApp = true;
    try {
      await joinWithCamera();
      expect(device.screenOn).toBe(true);
      await setHidden(true);
      expect(device.screenOn).toBe(false);
      await setHidden(false);
      expect(device.screenOn).toBe(true);
      await voice.stopCamera();
      expect(device.screenOn).toBe(false);
      await voice.startCamera();
      expect(device.screenOn).toBe(true);
      await voice.leaveVoice();
      expect(device.screenOn).toBe(false);
    } finally {
      device.mobile = false;
      device.androidApp = false;
      hidden = false;
    }
  });

  it("pauses a phone's camera while the page is hidden, rather than leaving it frozen", async () => {
    device.mobile = true;
    try {
      const me = await joinWithCamera();
      const camera = me.camera;
      await setHidden(true);
      expect(camera.isMuted).toBe(true);
      // Others see your picture; your camera is still on (published), only paused.
      expect(voice.getVoiceSnapshot()).toMatchObject({ cameraOn: true, cameras: [] });
      await setHidden(false);
      expect(camera.isMuted).toBe(false);
      expect(me.camera).toBe(camera);
      expect(voice.getVoiceSnapshot()).toMatchObject({ cameraOn: true, cameras: ['1'] });
    } finally {
      device.mobile = false;
      hidden = false;
    }
  });

  it("turns a phone's camera off when it can't come back", async () => {
    device.mobile = true;
    try {
      const me = await joinWithCamera();
      await setHidden(true);
      lk.state.cameraFails = true;
      await setHidden(false);
      expect(me.camera).toBe(null);
      expect(voice.getVoiceSnapshot()).toMatchObject({ cameraOn: false, cameraError: expect.any(String) });
    } finally {
      device.mobile = false;
      hidden = false;
    }
  });

  it("keeps a computer's camera going while the page is hidden", async () => {
    const me = await joinWithCamera();
    await setHidden(true);
    expect(me.camera.isMuted).toBe(false);
    await setHidden(false);
  });

  it('goes back to the camera it had when the other one fails', async () => {
    const me = await joinWithCamera();
    lk.state.cameraFails = true;
    await voice.switchCamera();
    expect(voice.getVoiceSnapshot()).toMatchObject({ cameraFacing: null, cameraError: expect.any(String) });
    expect(me.camera.restarts.map((o) => o.facingMode)).toEqual(['environment', 'user']);
  });
});

describe('voiceClient lost connections', () => {
  beforeEach(async () => {
    await voice.leaveVoice();
    lk.state.permissions = undefined;
  });

  const PEER_CONNECTION_DISCONNECTED = 13;
  // Over 5 minutes (rejoin.js REJOIN_FOR_MS) in the background.
  const LONG_AWAY_MS = 6 * 60 * 1000;
  const settle = async () => {
    await new Promise((resolve) => { setTimeout(resolve, 10); });
    await flush();
  };

  // Allowed the camera, also in the room joined again (reset after each test).
  async function joinAndLose({ camera = false } = {}) {
    lk.state.permissions = { canPublish: true, canPublishSources: [1, 2] };
    lk.state.capture = lk.deferred();
    lk.state.capture.resolve();
    await voice.joinVoice(1, 2);
    if (camera) await voice.startCamera();
    const lost = lk.state.room;
    await setHidden(true);
    lost.emit('Disconnected', PEER_CONNECTION_DISCONNECTED);
    await settle();
    return lost;
  }

  it('the Android app rejoins at once with the screen off, and brings the camera back when shown', async () => {
    device.mobile = true;
    device.androidApp = true;
    try {
      const lost = await joinAndLose({ camera: true });
      expect(lk.state.room).not.toBe(lost);
      expect(voice.getVoiceSnapshot()).toMatchObject({ status: 'connected', channelId: 2, cameraOn: false, cameraError: null });
      // Android refuses a camera in the background: it waits until the app is back.
      expect(lk.state.room.localParticipant.camera).toBeFalsy();
      await setHidden(false);
      await flush();
      expect(lk.state.room.localParticipant.camera).toBeTruthy();
    } finally {
      device.mobile = false;
      device.androidApp = false;
      hidden = false;
    }
  });

  it('a phone browser waits until it is shown, and still rejoins after a long time away', async () => {
    device.mobile = true;
    const now = Date.now();
    try {
      const lost = await joinAndLose();
      expect(lk.state.room).toBe(lost);
      expect(voice.getVoiceSnapshot()).toMatchObject({ status: 'reconnecting', channelId: 2 });
      vi.spyOn(Date, 'now').mockReturnValue(now + LONG_AWAY_MS);
      await setHidden(false);
      await settle();
      expect(lk.state.room).not.toBe(lost);
      expect(voice.getVoiceSnapshot()).toMatchObject({ status: 'connected', channelId: 2, error: null });
    } finally {
      vi.restoreAllMocks();
      device.mobile = false;
      hidden = false;
    }
  });

  it('a computer rejoins at once while hidden', async () => {
    try {
      const lost = await joinAndLose();
      expect(lk.state.room).not.toBe(lost);
      expect(voice.getVoiceSnapshot()).toMatchObject({ status: 'connected', channelId: 2 });
    } finally {
      hidden = false;
    }
  });
  afterAll(() => {
    lk.state.permissions = undefined;
  });
});

describe('voiceClient on an Android phone browser with the screen off', () => {
  beforeEach(async () => {
    await voice.leaveVoice();
    device.holdsMic = true;
  });
  afterAll(() => {
    device.holdsMic = false;
  });

  it('holds the microphone while muted or deafened in voice, and lets it go otherwise', async () => {
    await joinMuted();
    expect(device.micHeld).toBe(true);
    voice.setSelfMute(false);
    lk.state.capture.resolve();
    await flush();
    expect(device.micHeld).toBe(false);
    voice.setSelfDeaf(true);
    await flush();
    expect(device.micHeld).toBe(true);
    await voice.leaveVoice();
    expect(device.micHeld).toBe(false);
  });

  it('a phone browser keeps the screen on while in voice and shown', async () => {
    device.mobile = true;
    try {
      await joinMuted();
      expect(device.screenOn).toBe(true);
      await setHidden(true);
      expect(device.screenOn).toBe(false);
      await setHidden(false);
      expect(device.screenOn).toBe(true);
      await voice.leaveVoice();
      expect(device.screenOn).toBe(false);
    } finally {
      device.mobile = false;
      hidden = false;
    }
  });

  it('a computer and the Android app leave the screen alone without a camera', async () => {
    await joinMuted();
    expect(device.screenOn).toBe(false);
    await voice.leaveVoice();
    device.mobile = true;
    device.androidApp = true;
    try {
      await joinMuted();
      expect(device.screenOn).toBe(false);
    } finally {
      device.mobile = false;
      device.androidApp = false;
    }
  });

  it('never holds it elsewhere', async () => {
    device.holdsMic = false;
    await joinMuted();
    expect(device.micHeld).toBe(false);
  });
});

describe('voiceClient after the browser threw the page away', () => {
  beforeEach(async () => {
    await voice.leaveVoice();
    sessionStorage.clear();
  });

  it('remembers the channel while in it, and forgets it on leaving', async () => {
    await joinMuted();
    expect(JSON.parse(sessionStorage.getItem('voiceResume'))).toMatchObject({ guildId: 1, channelId: 2 });
    await voice.leaveVoice();
    expect(sessionStorage.getItem('voiceResume')).toBeNull();
  });

  it('joins the remembered channel again on the next load, once', async () => {
    sessionStorage.setItem('voiceResume', JSON.stringify({ guildId: 1, channelId: 2, at: Date.now() - 60 * 1000 }));
    expect(await voice.resumeVoiceAfterReload()).toBe(true);
    expect(voice.getVoiceSnapshot()).toMatchObject({ status: 'connected', guildId: 1, channelId: 2 });
    await voice.leaveVoice();
    expect(await voice.resumeVoiceAfterReload()).toBe(false);
  });

  it('not after RESUME_WITHIN_MS', async () => {
    sessionStorage.setItem('voiceResume', JSON.stringify({ guildId: 1, channelId: 2, at: Date.now() - voice.RESUME_WITHIN_MS - 1000 }));
    expect(await voice.resumeVoiceAfterReload()).toBe(false);
    expect(voice.getVoiceSnapshot().status).toBe('idle');
  });

  // Last: a page that's going stays gone for the rest of the file.
  it('forgets it when the page is closed or reloaded on purpose', async () => {
    await joinMuted();
    window.dispatchEvent(Object.assign(new Event('pagehide'), { persisted: false }));
    expect(sessionStorage.getItem('voiceResume')).toBeNull();
    voice.setSelfMute(false);
    await flush();
    expect(sessionStorage.getItem('voiceResume')).toBeNull();
  });
});
