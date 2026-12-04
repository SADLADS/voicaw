// @vitest-environment jsdom
import React, { useRef } from 'react';
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, fireEvent, act } from '@testing-library/react';

vi.mock('../services/interactionService', () => ({
  fetchCommands: vi.fn(async () => []),
  runCommand: vi.fn(),
  autocomplete: vi.fn(),
  handleInteractionResult: vi.fn((r) => r),
}));
vi.mock('../utils/api', () => ({ default: { get: vi.fn(), post: vi.fn(), put: vi.fn(), delete: vi.fn() } }));
vi.mock('../services/typingService', () => ({ noteTyping: vi.fn(), typingDone: vi.fn() }));

import Composer from './Composer';
import { editorFor } from '../editor/editorRegistry';
import { setDateSettings } from '../utils/dateFormat';

// "@time" in the message box (see Timestamps in docs/messages.md), alongside "@name" mentions.

function Harness({ people }) {
  const inputRef = useRef(null);
  return (
    <Composer
      chatId="channel-42"
      chatName="#general"
      isMobile={false}
      maxPlaintextLength={2000}
      inputRef={inputRef}
      onCancelReply={() => {}}
      setError={() => {}}
      showEmojiPicker={false}
      setShowEmojiPicker={() => {}}
      onSend={vi.fn()}
      people={people}
    />
  );
}

const box = () => document.getElementById('dm-input');
const type = (text) => act(() => { editorFor(box()).setText(text); });
const options = () => screen.queryAllByRole('option').map((o) => o.textContent);
const press = (key) => fireEvent.keyDown(box(), { key });
const text = () => editorFor(box()).getText();

// Wednesday 9 December 2026, 14:30:00 on this device.
const NOW = new Date(2026, 11, 9, 14, 30, 0);
const unix = (date) => Math.floor(date.getTime() / 1000);

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  setDateSettings({ date: 'dmy', time: '24' });
});
afterEach(() => {
  vi.useRealTimers();
  setDateSettings({ date: 'auto', time: 'auto' });
});

describe('@time', () => {
  it('offers "@time" after the people for "@ti", and picking it lists the formats', () => {
    render(<Harness people={[{ id: 5, username: 'tina' }, { id: 6, username: 'bob' }]} />);
    type('see you @ti');
    expect(options()).toHaveLength(2);
    expect(options()[0]).toContain('tina');
    expect(options()[1]).toContain('@time');
    press('ArrowDown');
    press('Enter');
    expect(text()).toBe('see you @time ');
    // It stays open on the formats for now.
    act(() => { editorFor(box()).setText('see you @time '); });
    expect(options()).toHaveLength(7);
    expect(screen.getByRole('listbox', { name: 'Timestamp' })).toBeTruthy();
  });

  it('works where there are no people to mention (notes)', () => {
    render(<Harness people={[]} />);
    type('@tim');
    expect(options()).toEqual([expect.stringContaining('@time')]);
  });

  it('puts the time the words say in, in the format picked', () => {
    render(<Harness people={[{ id: 5, username: 'bob' }]} />);
    type('meet @time tomorrow 8pm');
    expect(screen.getByText('tomorrow 8pm', { selector: 'strong' })).toBeTruthy();
    expect(options()[0]).toContain('10 December 2026, 20:00');
    expect(options()[0]).toContain('Date and time');
    expect(options()[2]).toContain('in 1 day');
    const at = unix(new Date(2026, 11, 10, 20, 0, 0));
    press('ArrowDown');
    press('ArrowDown');
    press('Tab');
    expect(text()).toBe(`meet <t:${at}:R> `);
  });

  it('is now for "@time" alone, with someone called "time" after the formats', () => {
    render(<Harness people={[{ id: 5, username: 'time' }, { id: 6, username: 'timekeeper' }, { id: 7, username: 'bob' }]} />);
    type('@time');
    const list = options();
    expect(list).toHaveLength(9);
    expect(list[0]).toContain('9 December 2026, 14:30');
    expect(list[7]).toContain('time');
    expect(list[8]).toContain('timekeeper');
    expect(screen.getByText('Members')).toBeTruthy();
    // Enter takes the first format...
    press('Enter');
    expect(text()).toBe(`<t:${unix(NOW)}:f> `);
    // ...and the person is a few rows down.
    type('@time');
    fireEvent.mouseDown(screen.getAllByRole('option')[7]);
    expect(text()).toBe('<@5> ');
  });

  it("shows a hint for words that aren't a time, and lets Enter through", () => {
    render(<Harness people={[{ id: 5, username: 'bob' }]} />);
    type('@time banana');
    expect(options()).toEqual([]);
    expect(screen.getByText(/Not a time I can read/)).toBeTruthy();
    press('Escape');
    expect(screen.queryByText(/Not a time I can read/)).toBeNull();
  });

  it("isn't \"@timer\" or an email address", () => {
    render(<Harness people={[{ id: 5, username: 'bob' }]} />);
    type('@timer');
    expect(options()).toEqual([]);
    type('me@time');
    expect(options()).toEqual([]);
  });
});
