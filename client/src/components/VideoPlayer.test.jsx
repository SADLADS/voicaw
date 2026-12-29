// @vitest-environment jsdom
import React from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import VideoPlayer from './VideoPlayer';
import { seedAttachmentCache } from '../services/attachmentCache';

const CANT_PLAY = "This video can't play in this browser.";
const COULDNT_LOAD = "Couldn't load this video.";

let load;
beforeEach(() => {
  vi.useFakeTimers();
  load = vi.spyOn(HTMLMediaElement.prototype, 'load').mockImplementation(() => {});
  vi.spyOn(HTMLMediaElement.prototype, 'play').mockResolvedValue();
  vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {});
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const fail = async (container) => {
  fireEvent.error(container.querySelector('video'));
  await act(() => vi.advanceTimersByTimeAsync(1500));
};

describe("VideoPlayer: a video played from its address that fails", () => {
  const player = () => render(<VideoPlayer src="https://files.test/a.mp4" name="a.mp4" />);

  it('is tried once more by itself, saying nothing', async () => {
    const { container } = player();
    load.mockClear();
    await fail(container);
    expect(load).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it("couldn't be loaded when its site can't be reached, with Retry", async () => {
    vi.stubGlobal('fetch', vi.fn(async () => { throw new TypeError('Failed to fetch'); }));
    const { container } = player();
    await fail(container);
    await fail(container);
    expect(screen.getByRole('alert')).toHaveTextContent(COULDNT_LOAD);
    load.mockClear();
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(load).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it("can't play when its data is there, even on a site that doesn't let pages read it", async () => {
    const fetch = vi.fn(async (url, { mode }) => {
      if (mode !== 'no-cors') throw new TypeError('CORS');
      return { ok: false, type: 'opaque' };
    });
    vi.stubGlobal('fetch', fetch);
    const { container } = player();
    await fail(container);
    await fail(container);
    expect(screen.getByRole('alert')).toHaveTextContent(CANT_PLAY);
  });

  it("couldn't be loaded when the file is gone", async () => {
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: false, status: 404 })));
    const { container } = player();
    await fail(container);
    await fail(container);
    expect(screen.getByRole('alert')).toHaveTextContent(COULDNT_LOAD);
  });
});

it("keeps a video's decrypted copy while its player is on the page, whatever else is opened", async () => {
  const revoke = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
  seedAttachmentCache('mine', 'blob:mine');
  const { unmount } = render(<VideoPlayer src="blob:mine" name="a.mp4" />);
  for (let i = 0; i < 200; i++) seedAttachmentCache(`other-${i}`, `blob:other-${i}`);
  await vi.advanceTimersByTimeAsync(5000);
  expect(revoke).not.toHaveBeenCalledWith('blob:mine');
  unmount();
  await vi.advanceTimersByTimeAsync(5000);
  expect(revoke).toHaveBeenCalledWith('blob:mine');
});
