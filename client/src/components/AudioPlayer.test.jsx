// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, fireEvent, waitFor, act } from '@testing-library/react';

vi.mock('../services/attachmentCache', () => ({
  loadDecryptedAttachment: vi.fn(async () => 'blob:whole'),
  getCachedAttachment: vi.fn(() => null),
  loadDecryptedPoster: vi.fn(),
  getCachedPoster: vi.fn(() => null),
  pinObjectUrl: vi.fn(),
  unpinObjectUrl: vi.fn(),
  discardObjectUrl: vi.fn(),
}));
vi.mock('../services/videoStream', () => ({
  canStream: vi.fn(async () => true),
  streamUrl: vi.fn(() => '/__voicaw-media/stream-1'),
  isStreamUrl: vi.fn((url) => url.startsWith('/__voicaw-media/')),
  streamFailed: vi.fn(async () => true),
  releaseStream: vi.fn(),
}));
vi.mock('../utils/mediaReachable', () => ({ canReach: vi.fn(async () => true) }));

import Attachment from './Attachment';
import MessageFiles from './MessageFiles';
import VoiceMessage from './VoiceMessage';
import { ConfigContext } from '../contexts';
import { loadDecryptedAttachment } from '../services/attachmentCache';
import { canStream, streamFailed, streamUrl, releaseStream } from '../services/videoStream';
import { canReach } from '../utils/mediaReachable';
import { buildAttachmentUrl } from '../services/attachmentCrypto';

const soundUrl = (type, extra = {}) => buildAttachmentUrl('https://s3.test/uploads/abc.bin', {
  key: 'KEY', type, size: 2048, nonce: 'NNNNNNNNNNNNNNNN', ...extra,
});
const show = (type, name, extra) => render(
  <ConfigContext.Provider value={{ s3Endpoint: 'https://s3.test' }}><Attachment src={soundUrl(type, extra)} alt={name} /></ConfigContext.Provider>
);
const audioIn = (container) => container.querySelector('audio');
// jsdom loads nothing: says the file is there, `seconds` long.
async function loaded(audio, seconds = 60) {
  Object.defineProperty(audio, 'duration', { value: seconds, configurable: true });
  await act(async () => { fireEvent.loadedMetadata(audio); });
}

beforeEach(() => {
  vi.clearAllMocks();
  canStream.mockResolvedValue(true);
  streamFailed.mockResolvedValue(true);
  canReach.mockResolvedValue(true);
  const media = window.HTMLMediaElement.prototype;
  vi.spyOn(media, 'canPlayType').mockImplementation((type) => (/wma|aiff/.test(type) ? '' : 'maybe'));
  vi.spyOn(media, 'play').mockImplementation(function play() {
    fireEvent.play(this);
    return Promise.resolve();
  });
  vi.spyOn(media, 'pause').mockImplementation(function pause() { fireEvent.pause(this); });
});
afterEach(() => vi.restoreAllMocks());

describe('sounds sent as files', () => {
  it.each([
    ['audio/mpeg', 'song.mp3', 'audio/mpeg'],
    ['audio/x-wav', 'song.wav', 'audio/wav'],
    ['application/octet-stream', 'song.flac', 'audio/flac'],
  ])('streams %s (%s) once Play is pressed, nothing before', async (type, name, played) => {
    const { container, unmount } = show(type, name, { duration: 75 });
    const audio = audioIn(container);
    expect(audio).not.toHaveAttribute('src');
    expect(streamUrl).not.toHaveBeenCalled();
    expect(screen.getByText('0:00 / 1:15')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: `Play ${name}` }));
    await waitFor(() => expect(audio).toHaveAttribute('src', '/__voicaw-media/stream-1'));
    expect(streamUrl.mock.calls[0][0].type).toBe(played);
    await loaded(audio);
    expect(screen.getByRole('button', { name: `Pause ${name}` })).toBeInTheDocument();
    expect(loadDecryptedAttachment).not.toHaveBeenCalled();
    unmount();
    expect(releaseStream).toHaveBeenCalledWith('/__voicaw-media/stream-1');
  });

  it('downloads it whole where streaming is not available, or fails', async () => {
    const { container } = show('audio/wav', 'song.wav');
    const audio = audioIn(container);
    fireEvent.click(screen.getByRole('button', { name: 'Play song.wav' }));
    await waitFor(() => expect(audio).toHaveAttribute('src', '/__voicaw-media/stream-1'));
    fireEvent.error(audio);
    await waitFor(() => expect(audio).toHaveAttribute('src', 'blob:whole'));
  });

  it('is a file to download when the browser cannot play it', async () => {
    streamFailed.mockResolvedValue(false);
    const { container } = show('audio/wav', 'odd.wav');
    fireEvent.click(screen.getByRole('button', { name: 'Play odd.wav' }));
    await waitFor(() => expect(audioIn(container)).toHaveAttribute('src'));
    fireEvent.error(audioIn(container));
    await waitFor(() => expect(container.querySelector('.attachment-file')).toBeInTheDocument());
    expect(audioIn(container)).toBeNull();
  });

  it('never offers a player for a format the browser says no to', () => {
    const { container } = show('audio/x-ms-wma', 'old.wma');
    expect(container.querySelector('.attachment-file')).toBeInTheDocument();
    expect(audioIn(container)).toBeNull();
  });

  it('says so and tries again when the download fails', async () => {
    canStream.mockResolvedValue(false);
    loadDecryptedAttachment.mockRejectedValueOnce(new Error('offline'));
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const { container } = show('audio/wav', 'song.wav');
    fireEvent.click(screen.getByRole('button', { name: 'Play song.wav' }));
    expect(await screen.findByText("Couldn't play")).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Play song.wav' }));
    await waitFor(() => expect(audioIn(container)).toHaveAttribute('src', 'blob:whole'));
  });

  it("gives a bot's sound the same player, loading nothing before Play", async () => {
    const url = 'https://s3.test/uploads/webhooks/1/beep.wav';
    const { container } = render(<MessageFiles attachments={[{ id: '1', filename: 'beep.wav', url, content_type: 'audio/wav', size: 10 }]} />);
    expect(audioIn(container)).not.toHaveAttribute('src');
    fireEvent.click(screen.getByRole('button', { name: 'Play beep.wav' }));
    await waitFor(() => expect(audioIn(container)).toHaveAttribute('src', url));
  });

  it('pauses a voice message when it starts', async () => {
    const voice = render(<VoiceMessage src="blob:voice" duration={3} name="v" />);
    const file = show('audio/wav', 'song.wav');
    fireEvent.click(screen.getByRole('button', { name: 'Play voice message' }));
    expect(screen.getByRole('button', { name: 'Pause voice message' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Play song.wav' }));
    await waitFor(() => expect(audioIn(file.container)).toHaveAttribute('src'));
    await loaded(audioIn(file.container));
    expect(screen.getByRole('button', { name: 'Play voice message' })).toBeInTheDocument();
    voice.unmount();
  });
});
