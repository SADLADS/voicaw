// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { renderHook, waitFor, act } from '@testing-library/react';

let emit;
vi.mock('../utils/ws-client', () => ({
  onGroupEvent: (callback) => {
    emit = callback;
    return () => {};
  },
}));
vi.mock('../services/groupService', () => ({ fetchGroups: vi.fn() }));
vi.mock('../services/groupKeys', () => ({ groupProfileOf: vi.fn(async () => null), openGroup: vi.fn(async () => {}) }));
vi.mock('../services/groupCache', () => ({ forgetGroup: vi.fn() }));

import { useGroupList } from './useGroupList';
import { fetchGroups } from '../services/groupService';

const group = (id, unread) => ({ id, owner_id: 1, members: [], last_timestamp: 100, unread });

describe('useGroupList', () => {
  it('clears a group read on another device, and recounts a partly read one', async () => {
    fetchGroups.mockResolvedValueOnce([group(3, 4), group(4, 2)]);
    const { result } = renderHook(() => useGroupList({ userId: 1, activeGroupId: null }));
    await waitFor(() => expect(result.current.groups).toHaveLength(2));

    act(() => emit({ type: 'group_dm_read', groupId: 3, allRead: true }));
    expect(result.current.groups.map((g) => g.unread)).toEqual([0, 2]);

    fetchGroups.mockResolvedValueOnce([group(3, 0), group(4, 1)]);
    act(() => emit({ type: 'group_dm_read', groupId: 4, allRead: false }));
    await waitFor(() => expect(result.current.groups.map((g) => g.unread)).toEqual([0, 1]));
  });
});
