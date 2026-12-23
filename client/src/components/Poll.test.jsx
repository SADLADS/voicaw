// @vitest-environment jsdom
import React from 'react';
import { afterEach, describe, it, expect, vi } from 'vitest';
import { render, screen, cleanup, act } from '@testing-library/react';
import Poll from './Poll';

const now = () => Math.floor(Date.now() / 1000);
const poll = {
  question: 'Lunch?', multi: false, open: false, round: null, hidden: true, duration: 3600, endedAt: null,
  options: [{ id: 'aaaa1111', text: 'Pizza', emoji: null }, { id: 'bbbb2222', text: 'Soup', emoji: null }],
};
const vote = (id, userId, optionId) => ({ id, user_id: userId, emoji: `poll:${optionId}`, timestamp: now() });
const votes = [vote(1, 2, 'aaaa1111'), vote(2, 3, 'aaaa1111')];
const draw = (props) => render(
  <Poll poll={poll} reactions={votes} userId={1} authorId={1} names={{}} sentAt={now() - 60} onVote={vi.fn()} onEnd={vi.fn()} {...props} />
);

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('a poll with hidden results', () => {
  it('shows its author only how many voted, with no way to the results', () => {
    const { container } = draw();
    expect(screen.getByText(/2 people have voted/)).toBeTruthy();
    expect(screen.getByText(/Results hidden until it closes/)).toBeTruthy();
    expect(screen.queryByText('Show results')).toBeNull();
    expect(container.textContent).not.toMatch(/%/);
  });

  it('marks your own vote once you voted, and nothing about the others', () => {
    const { container } = draw({ userId: 2 });
    expect(container.querySelector('.poll-option.mine').textContent).toContain('Pizza');
    expect(container.querySelector('.poll-bar, .leading, .poll-count, button.poll-option')).toBeNull();
    expect(screen.getByText('Remove vote')).toBeTruthy();
  });

  it('shows the results once it has closed', () => {
    const { container } = draw({ poll: { ...poll, endedAt: now() } });
    expect(screen.getByText(/2 votes · 100%/)).toBeTruthy();
    expect(container.textContent).not.toContain('Results hidden');
  });

  it('asks the server for the votes when it closes, again until they come, not showing wrong results', async () => {
    vi.useFakeTimers();
    const onReveal = vi.fn().mockRejectedValueOnce(new Error('offline')).mockResolvedValueOnce(false).mockResolvedValue(true);
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { container } = draw({ reactions: [], hiddenVoters: 2, sentAt: now() - 3590, onReveal });
    expect(onReveal).not.toHaveBeenCalled();
    await act(() => vi.advanceTimersByTimeAsync(11_000));
    expect(onReveal).toHaveBeenCalledTimes(1);
    expect(screen.getByText(/Getting the results/).textContent).toMatch(/2 people have voted · Poll closed/);
    expect(container.querySelector('.poll-count')).toBeNull();
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    expect(onReveal).toHaveBeenCalledTimes(3);
  });
});
