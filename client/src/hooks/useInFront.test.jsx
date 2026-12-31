// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { renderHook, act } from '@testing-library/react';
import { useInFront, useReadInFront } from './useInFront';

let focused;
const setFocus = (value) => act(async () => {
  focused = value;
  window.dispatchEvent(new Event(value ? 'focus' : 'blur'));
});

beforeEach(() => {
  focused = true;
  vi.spyOn(document, 'hasFocus').mockImplementation(() => focused);
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('useInFront', () => {
  it('follows the window', async () => {
    const { result } = renderHook(() => useInFront());
    expect(result.current).toBe(true);
    await setFocus(false);
    expect(result.current).toBe(false);
    await setFocus(true);
    expect(result.current).toBe(true);
  });
});

describe('useReadInFront', () => {
  const setup = () => renderHook(({ chat }) => useReadInFront(chat), { initialProps: { chat: 'a' } });

  it('reads at once in front; otherwise only the latest, once back', async () => {
    const { result } = setup();
    const now = vi.fn();
    result.current(now, { opening: true });
    expect(now).toHaveBeenCalledWith({ opening: true });

    await setFocus(false);
    const [older, newer] = [vi.fn(), vi.fn()];
    result.current(older, { opening: true });
    result.current(newer);
    expect(newer).not.toHaveBeenCalled();
    await setFocus(true);
    expect(older).not.toHaveBeenCalled();
    expect(newer.mock.calls).toEqual([[{ opening: true }]]);
    await setFocus(false);
    await setFocus(true);
    expect(newer).toHaveBeenCalledTimes(1);
  });

  it('reads on a focus even when no blur was reported', async () => {
    const { result } = setup();
    focused = false;
    const run = vi.fn();
    result.current(run);
    await setFocus(true);
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("doesn't read a chat that was left meanwhile", async () => {
    const { result, rerender } = setup();
    await setFocus(false);
    const run = vi.fn();
    result.current(run);
    rerender({ chat: 'b' });
    await setFocus(true);
    expect(run).not.toHaveBeenCalled();
  });

  it('tries a failed read again', async () => {
    vi.useFakeTimers();
    const { result } = setup();
    const run = vi.fn().mockResolvedValueOnce(false).mockResolvedValue(true);
    await act(async () => { result.current(run, { opening: true }); });
    await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
    expect(run.mock.calls).toEqual([[{ opening: true }], [{ opening: true }]]);
    await act(async () => { await vi.advanceTimersByTimeAsync(60000); });
    expect(run).toHaveBeenCalledTimes(2);
  });
});
