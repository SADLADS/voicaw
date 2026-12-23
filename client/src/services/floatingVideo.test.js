// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  bringBackVideo, closeFloatingVideo, floatVideo, getFloatingVideo, parkingSpot, reclaimVideo,
  noteDeletionEvent, registerVideoPlayer, resetFloatingVideo, setFloatingMode, videoMessageDeleted,
} from './floatingVideo';
import { cornerHolder, leaveCorner, resetCornerSlot, wantCorner } from './cornerSlot';
import { claimPlayback } from '../utils/videoPlayer';

function playingVideo() {
  const element = document.createElement('video');
  element.pause = vi.fn();
  document.body.appendChild(element);
  return element;
}

function entry(key = 'a', extra = {}) {
  return { key, element: playingVideo(), src: `blob:${key}`, name: `${key}.mp4`, release: vi.fn(), origin: { path: '/dm/2' }, ...extra };
}

beforeEach(() => {
  resetFloatingVideo();
  resetCornerSlot();
});
afterEach(() => {
  resetFloatingVideo();
  resetCornerSlot();
});

describe('a video playing on outside its message', () => {
  it('goes to the corner (taking it) and waits in the page, playing, until the corner holds it', () => {
    const video = entry();
    expect(floatVideo(video)).toBe(true);
    expect(getFloatingVideo()).toMatchObject({ key: 'a', mode: 'corner' });
    expect(cornerHolder()).toBe('video');
    expect(video.element.parentNode).toBe(parkingSpot());
    expect(video.element.pause).not.toHaveBeenCalled();
  });

  it('is refused the corner while a stream or Watch Together has it (first come, first served)', () => {
    wantCorner('stream');
    const video = entry();
    expect(floatVideo(video)).toBe(false);
    expect(getFloatingVideo()).toBeNull();
    // A window isn't the corner.
    expect(floatVideo(video, 'window')).toBe(true);
    expect(cornerHolder()).toBe('stream');
    leaveCorner('stream');
  });

  it('gives the corner up when it moves to a window, and back only if still free', () => {
    floatVideo(entry());
    expect(setFloatingMode('window')).toBe(true);
    expect(cornerHolder()).toBeNull();
    wantCorner('watchParty');
    expect(setFloatingMode('corner')).toBe(false);
    expect(getFloatingVideo().mode).toBe('window');
  });

  it('is taken back by its own player only', () => {
    const video = entry('a');
    floatVideo(video);
    expect(reclaimVideo('b')).toBeNull();
    expect(reclaimVideo('a')).toMatchObject({ key: 'a', element: video.element });
    expect(getFloatingVideo()).toBeNull();
    expect(cornerHolder()).toBeNull();
    // Taken back, it's the player's again: nothing released.
    expect(video.release).not.toHaveBeenCalled();
  });

  it('closing stops it and frees what it held', () => {
    const video = entry();
    floatVideo(video);
    closeFloatingVideo();
    expect(video.element.pause).toHaveBeenCalled();
    expect(video.release).toHaveBeenCalledTimes(1);
    expect(video.element.isConnected).toBe(false);
    expect(getFloatingVideo()).toBeNull();
    expect(cornerHolder()).toBeNull();
  });

  it('another video starting replaces it; playing it again does not', () => {
    const video = entry();
    floatVideo(video);
    claimPlayback(video.element);
    expect(getFloatingVideo()).not.toBeNull();
    claimPlayback(document.createElement('video'));
    expect(getFloatingVideo()).toBeNull();
    expect(video.release).toHaveBeenCalled();
  });

  it('a second video floating closes the first', () => {
    const first = entry('a');
    floatVideo(first, 'window');
    floatVideo(entry('b'));
    expect(first.release).toHaveBeenCalled();
    expect(getFloatingVideo().key).toBe('b');
  });

  it('Bring back hands it to its message\'s player if one is on the page, else the corner', () => {
    const video = entry('a');
    const take = vi.fn();
    const unregister = registerVideoPlayer('a', take);
    floatVideo(video, 'window');
    bringBackVideo();
    expect(take).toHaveBeenCalledWith(expect.objectContaining({ key: 'a', element: video.element }));
    expect(getFloatingVideo()).toBeNull();

    unregister();
    floatVideo(video, 'window');
    bringBackVideo();
    expect(getFloatingVideo().mode).toBe('corner');
  });

  it('Bring back with nowhere to go (no player, corner taken) stops it', () => {
    const video = entry('a');
    floatVideo(video, 'window');
    wantCorner('stream');
    bringBackVideo();
    expect(getFloatingVideo()).toBeNull();
    expect(video.release).toHaveBeenCalled();
  });
});

describe('a deleted message\'s video', () => {
  const at = (chatId, messageId) => ({ origin: { path: '/x', chatId, messageId } });

  it('stops in the corner (or its window) when its message is deleted', () => {
    const video = entry('a', at('channel-4', '90'));
    floatVideo(video);
    noteDeletionEvent({ type: 'guild_message_delete', channelId: 4, messageId: 91 });
    expect(getFloatingVideo()).not.toBeNull();
    noteDeletionEvent({ type: 'guild_message_delete', channelId: 4, messageId: 90 });
    expect(getFloatingVideo()).toBeNull();
    expect(video.element.pause).toHaveBeenCalled();
    expect(video.release).toHaveBeenCalled();

    const popped = entry('b', at('7', '12'));
    floatVideo(popped, 'window');
    videoMessageDeleted('dm', 12);
    expect(getFloatingVideo()).toBeNull();
  });

  it("isn't handed to the corner once deleted (its player going with the message)", () => {
    noteDeletionEvent({ type: 'group_dm_message_delete', groupId: 3, messageId: 5 });
    expect(floatVideo(entry('a', at('group-3', '5')))).toBe(false);
    expect(getFloatingVideo()).toBeNull();
    // The same id in another kind of chat is another message.
    expect(floatVideo(entry('b', at('channel-3', '5')))).toBe(true);
  });

  it('stops when its whole thread or bot conversation is deleted', () => {
    floatVideo(entry('a', at('channel-8', '1')));
    noteDeletionEvent({ type: 'guild_thread_delete', channelId: 2, threadId: 8 });
    expect(getFloatingVideo()).toBeNull();
    floatVideo(entry('b', at('bot-dm-6', '1')));
    noteDeletionEvent({ type: 'bot_dm_delete', dmId: 6 });
    expect(getFloatingVideo()).toBeNull();
  });
});
