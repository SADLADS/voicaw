// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { audioType, playableAudioType } from './audioFile';
import { typeFromName } from './fileTypeFromName';

afterEach(() => vi.restoreAllMocks());

describe('audioType', () => {
  it('knows the formats by the names systems give them', () => {
    expect(audioType('audio/mpeg', 'a')).toBe('audio/mpeg');
    expect(audioType('audio/x-wav', 'a.wav')).toBe('audio/wav');
    expect(audioType('audio/vnd.wave', 'a.wav')).toBe('audio/wav');
    expect(audioType('audio/x-m4a', 'a.m4a')).toBe('audio/mp4');
    expect(audioType('audio/webm;codecs=opus', 'a.webm')).toBe('audio/webm');
  });

  it('goes by the name when the type says nothing', () => {
    expect(audioType('', 'Song.WAV')).toBe('audio/wav');
    expect(audioType('application/octet-stream', 'song.flac')).toBe('audio/flac');
    expect(audioType(null, 'song.opus')).toBe('audio/ogg');
    expect(typeFromName('song.mp3')).toBe('audio/mpeg');
  });

  it('is null for anything else, whatever its name', () => {
    expect(audioType('video/mp4', 'song.mp3')).toBeNull();
    expect(audioType('application/zip', 'song.mp3')).toBeNull();
    expect(audioType('', 'notes.txt')).toBeNull();
    expect(audioType('', 'x.constructor')).toBeNull();
    expect(typeFromName('notes.txt')).toBe('application/octet-stream');
  });
});

it('playableAudioType leaves out what the browser says it can’t play', () => {
  vi.spyOn(window.HTMLMediaElement.prototype, 'canPlayType').mockImplementation((type) => (type === 'audio/wav' ? 'maybe' : ''));
  expect(playableAudioType('audio/x-wav', 'a.wav')).toBe('audio/wav');
  expect(playableAudioType('audio/x-ms-wma', 'a.wma')).toBeNull();
});
