// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import ContextMenu from './ContextMenu';

const items = [
  { key: 'mute', label: 'Mute', submenu: { title: 'Mute for', items: [{ key: 'hour', label: 'An hour' }] } },
];
const anchor = { left: 0, right: 0, top: 0, bottom: 0 };

describe('ContextMenu and Back', () => {
  it("closes a phone's submenu, then the menu", async () => {
    const onClose = vi.fn();
    render(<ContextMenu title="Chat" label="Chat" items={items} sheet onClose={onClose} />);
    const item = screen.getByRole('menuitem', { name: 'Mute' });
    fireEvent.pointerDown(item);
    fireEvent.click(item);
    expect(screen.getByText('An hour')).toBeInTheDocument();

    window.history.back();
    await waitFor(() => expect(screen.queryByText('An hour')).not.toBeInTheDocument());
    expect(onClose).not.toHaveBeenCalled();
    window.history.back();
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it('leaves history alone on a computer', () => {
    const before = window.history.length;
    const state = window.history.state;
    render(<ContextMenu label="Chat" items={items} anchor={anchor} onClose={vi.fn()} />);
    expect(window.history.length).toBe(before);
    expect(window.history.state).toEqual(state);
  });
});
