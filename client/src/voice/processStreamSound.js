// A screen share's sound in the desktop app on Windows (soundFrom 'process'): the app records
// it with Windows' per-process loopback, without Voicaw's own sound (electron/processSound.js),
// and hands its PCM over a piece at a time; here it becomes a MediaStreamTrack (a
// MediaStreamTrackGenerator fed AudioData) to publish as the share's sound.

// Resolves to { track, stop } once the sound is coming; throws if it can't start (with the
// app's `code`). `stop()` ends it (the recording too); it also ends by itself if the
// recording stops, or once the track has been stopped.
export async function captureProcessSound({
  bridge,
  Generator = globalThis.MediaStreamTrackGenerator,
  AudioDataType = globalThis.AudioData,
} = {}) {
  if (!bridge || typeof Generator !== 'function' || typeof AudioDataType !== 'function') {
    throw Object.assign(new Error('No per-program sound here'), { code: 'unsupported' });
  }
  const generator = new Generator({ kind: 'audio' });
  const writer = generator.writable.getWriter();
  let format = null; // { id, sampleRate, channels } once started
  const early = []; // what came before start() resolved
  let frames = 0;
  let ended = false;

  const stop = () => {
    if (ended) return;
    ended = true;
    unsubscribe();
    bridge.stop();
    writer.close().catch(() => {});
    generator.stop();
  };

  const write = (data) => {
    if (ended || generator.readyState === 'ended') {
      stop();
      return;
    }
    const bytes = data instanceof Uint8Array ? data : new Uint8Array(data);
    const count = Math.floor(bytes.byteLength / (2 * format.channels));
    if (count <= 0) return;
    const audio = new AudioDataType({
      format: 's16',
      sampleRate: format.sampleRate,
      numberOfChannels: format.channels,
      numberOfFrames: count,
      timestamp: Math.round((frames * 1e6) / format.sampleRate),
      data: bytes,
    });
    frames += count;
    writer.write(audio).catch(() => stop());
  };

  const unsubscribe = bridge.onData((message) => {
    if (!format) {
      early.push(message);
      return;
    }
    if (message?.id !== format.id) return;
    if (message.data == null) stop();
    else write(message.data);
  });

  const result = await bridge.start();
  if (!result || result.error) {
    ended = true;
    unsubscribe();
    writer.close().catch(() => {});
    generator.stop();
    throw Object.assign(new Error(result?.error?.message || 'The sound did not start'), { code: result?.error?.code ?? 'failed' });
  }
  format = { id: result.id, sampleRate: result.sampleRate, channels: result.channels };
  for (const message of early.splice(0)) {
    if (message?.id !== format.id) continue;
    if (message.data == null) stop();
    else write(message.data);
  }
  return { track: generator, stop };
}
