// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { renderHook, waitFor, act } from '@testing-library/react';

let emit;
let setConnection;
vi.mock('../utils/ws-client', () => ({
  onGuildEvent: (callback) => {
    emit = callback;
    return () => {};
  },
  onConnectionState: (callback) => {
    setConnection = callback;
    return () => {};
  },
}));
vi.mock('../services/guildService', () => ({
  fetchGuilds: vi.fn(async () => [
    { id: 5, name: 'Alpha', owner: 1, icon_version: 0, voice: { 50: [2] } },
    { id: 6, name: 'Beta', owner: 2, icon_version: 0, voice: {} },
  ]),
  fetchGuildUnread: vi.fn(async () => []),
  fetchGuildFolders: vi.fn(async () => []),
  fetchChannelMutes: vi.fn(async () => []),
  fetchGuildMutes: vi.fn(async () => []),
  fetchCategoryMutes: vi.fn(async () => []),
  fetchChannelNotifications: vi.fn(async () => []),
  fetchAllEmojis: vi.fn(async () => []),
  fetchGuild: vi.fn(),
  saveGuildOrder: vi.fn(),
}));

import { useGuildList } from './useGuildList';
import { fetchAllEmojis, fetchCategoryMutes, fetchGuild, fetchGuildFolders, fetchGuildMutes, fetchGuildUnread, saveGuildOrder } from '../services/guildService';

const voiceState = (guildId, channelId, userId, joined = true) => ({
  type: 'guild_voice_state', guildId, channelId, userId, state: joined ? { user_id: userId } : null,
});

describe('useGuildList guildVoice', () => {
  it('follows who is in voice in every guild, and whether it is you', async () => {
    const { result } = renderHook(() => useGuildList({ userId: 1, activeChannelId: null }));
    await waitFor(() => expect(result.current.guildVoice).toEqual({ 5: 'others' }));
    // The list's summaries don't carry the voice map.
    expect(result.current.guilds[0]).not.toHaveProperty('voice');

    act(() => emit(voiceState(6, 60, 1)));
    expect(result.current.guildVoice).toEqual({ 5: 'others', 6: 'self' });

    // Moving channel (left the first, joined the second), then leaving.
    act(() => emit(voiceState(5, 50, 2, false)));
    act(() => emit(voiceState(5, 51, 2)));
    expect(result.current.guildVoice[5]).toBe('others');
    act(() => emit(voiceState(5, 51, 2, false)));
    expect(result.current.guildVoice).toEqual({ 6: 'self' });

    // A layout (opening the guild, or guild_update) says who's in as you can now see it.
    act(() => emit({
      type: 'guild_update',
      guild: { id: 6, name: 'Beta', owner: 2, icon_version: 0, categories: [], channels: [{ id: 61, type: 'voice', voice: [{ user_id: 3 }] }] },
    }));
    expect(result.current.guildVoice).toEqual({ 6: 'others' });
  });
});

describe('useGuildList reconnecting', () => {
  it("fetches the opened guilds' layouts again, so voice leaves missed while offline go", async () => {
    const layout = (voice) => ({ id: 5, name: 'Alpha', owner: 1, icon_version: 0, categories: [], channels: [{ id: 50, type: 'voice', voice }] });
    fetchGuild.mockResolvedValueOnce(layout([{ user_id: 2 }, { user_id: 3 }]));
    const { result } = renderHook(() => useGuildList({ userId: 1, activeChannelId: null }));
    await waitFor(() => expect(result.current.loaded).toBe(true));
    await act(() => result.current.loadGuild(5));
    expect(result.current.layouts[5].channels[0].voice).toHaveLength(2);

    // Offline (a phone's app in the background) while both leave: no event reaches it.
    act(() => setConnection('connecting'));
    fetchGuild.mockClear();
    fetchGuild.mockResolvedValueOnce(layout([]));
    act(() => setConnection('online'));
    await waitFor(() => expect(result.current.layouts[5].channels[0].voice).toEqual([]));
    expect(fetchGuild).toHaveBeenCalledTimes(1);
    expect(fetchGuild).toHaveBeenCalledWith('5');
    expect(result.current.guildVoice).toEqual({});
  });
});

describe('useGuildList emojis', () => {
  it("loads a guild's emoji when you join it", async () => {
    const { result } = renderHook(() => useGuildList({ userId: 1, activeChannelId: null }));
    await waitFor(() => expect(result.current.guilds).toHaveLength(2));
    expect(result.current.emojis).toEqual({});

    const emoji = { id: 70, guild_id: 7, name: 'wave', animated: 0 };
    fetchAllEmojis.mockResolvedValueOnce([emoji]);
    act(() => emit({ type: 'guild_add', guild: { id: 7, name: 'Gamma', owner: 3, icon_version: 0 } }));
    await waitFor(() => expect(result.current.emojis).toEqual({ 7: [emoji] }));

    // A guild already in the list (opening it, guild_update) doesn't fetch them again.
    const calls = fetchAllEmojis.mock.calls.length;
    act(() => emit({ type: 'guild_update', guild: { id: 7, name: 'Gamma 2', owner: 3, icon_version: 0 } }));
    expect(fetchAllEmojis).toHaveBeenCalledTimes(calls);
  });
});

describe('useGuildList guild mutes', () => {
  it('drops a channel read on another device, mentions and all, and recounts a partly read one', async () => {
    fetchGuildUnread.mockResolvedValueOnce([
      { channel_id: 50, guild_id: 5, count: 3, mentions: 2 },
      { channel_id: 60, guild_id: 6, count: 2, mentions: 0 },
    ]);
    const { result } = renderHook(() => useGuildList({ userId: 1, activeChannelId: null }));
    await waitFor(() => expect(result.current.unread).toHaveLength(2));

    act(() => emit({ type: 'guild_channel_read', guildId: 5, channelId: 50, allRead: true }));
    expect(result.current.unread.map((u) => u.channel_id)).toEqual([60]);

    fetchGuildUnread.mockResolvedValueOnce([{ channel_id: 60, guild_id: 6, count: 1, mentions: 0 }]);
    act(() => emit({ type: 'guild_channel_read', guildId: 6, channelId: 60, allRead: false }));
    await waitFor(() => expect(result.current.unread[0].count).toBe(1));
  });

  it("leaves a muted guild's unread messages out, but not its mentions, until unmuted or run out", async () => {
    fetchGuildUnread.mockResolvedValueOnce([
      { channel_id: 50, guild_id: 5, count: 3, mentions: 0 },
      { channel_id: 51, guild_id: 5, count: 1, mentions: 1 },
      { channel_id: 60, guild_id: 6, count: 2, mentions: 0 },
    ]);
    fetchGuildMutes.mockResolvedValueOnce([{ guild_id: 5, until: null }]);
    const { result } = renderHook(() => useGuildList({ userId: 1, activeChannelId: null }));
    await waitFor(() => expect(result.current.isGuildMuted(5)).toBe(true));
    await waitFor(() => expect(result.current.unread).toHaveLength(3));
    expect(result.current.activeUnread.map((u) => u.channel_id)).toEqual([51, 60]);
    expect(result.current.isMuted(50)).toBe(false);

    // Muted on another device for a minute; unmuted.
    const until = Math.floor(Date.now() / 1000) + 60;
    act(() => emit({ type: 'guild_mute', guildId: 6, muted: true, until }));
    expect(result.current.guildMutes[6]).toEqual({ until });
    expect(result.current.activeUnread.map((u) => u.channel_id)).toEqual([51]);
    act(() => emit({ type: 'guild_mute', guildId: 5, muted: false, until: null }));
    expect(result.current.activeUnread.map((u) => u.channel_id)).toEqual([50, 51]);

    // The timed one ends by itself.
    vi.useFakeTimers({ toFake: ['setTimeout', 'Date'] });
    try {
      act(() => emit({ type: 'guild_mute', guildId: 6, muted: true, until: Math.floor(Date.now() / 1000) + 60 }));
      act(() => vi.advanceTimersByTime(61_000));
      expect(result.current.isGuildMuted(6)).toBe(false);
    } finally {
      vi.useRealTimers();
    }

    // Leaving the guild forgets its mute.
    act(() => emit({ type: 'guild_mute', guildId: 6, muted: true, until: null }));
    act(() => emit({ type: 'guild_remove', guildId: 6 }));
    expect(result.current.guildMutes).toEqual({});
  });
});

describe('useGuildList category mutes', () => {
  it("leaves a muted category's channels and threads out, but not their mentions, until unmuted or run out", async () => {
    fetchGuildUnread.mockResolvedValueOnce([
      { channel_id: 50, guild_id: 5, category_id: 9, count: 3, mentions: 0 },
      { channel_id: 51, guild_id: 5, category_id: 9, count: 1, mentions: 1 },
      { channel_id: 52, guild_id: 5, category_id: null, count: 2, mentions: 0 },
    ]);
    fetchCategoryMutes.mockResolvedValueOnce([{ category_id: 9, guild_id: 5, until: null }]);
    const { result } = renderHook(() => useGuildList({ userId: 1, activeChannelId: null }));
    await waitFor(() => expect(result.current.isCategoryMuted(9)).toBe(true));
    await waitFor(() => expect(result.current.unread).toHaveLength(3));
    expect(result.current.activeUnread.map((u) => u.channel_id)).toEqual([51, 52]);
    expect(result.current.isMuted(50)).toBe(true);
    expect(result.current.isMuted(52)).toBe(false);
    expect(result.current.mutes).toEqual({});

    // An opened guild's layout says where its channels and threads are, moves included.
    act(() => emit({
      type: 'guild_update',
      guild: {
        id: 5, name: 'Alpha', owner: 1, icon_version: 0, categories: [{ id: 9 }, { id: 10 }],
        channels: [{ id: 50, type: 'text', category_id: 10 }, { id: 53, type: 'text', category_id: 9 }],
        threads: [{ id: 54, parent_id: 53, joined: true }],
      },
    }));
    expect(result.current.isMuted(50)).toBe(false);
    expect(result.current.isMuted(53)).toBe(true);
    expect(result.current.isMuted(54)).toBe(true);

    // Unmuted on another device; muted again for a minute, which ends by itself.
    act(() => emit({ type: 'guild_category_mute', guildId: 5, categoryId: 9, muted: false, until: null }));
    expect(result.current.isMuted(53)).toBe(false);
    vi.useFakeTimers({ toFake: ['setTimeout', 'Date'] });
    try {
      act(() => emit({ type: 'guild_category_mute', guildId: 5, categoryId: 9, muted: true, until: Math.floor(Date.now() / 1000) + 60 }));
      expect(result.current.isMuted(53)).toBe(true);
      act(() => vi.advanceTimersByTime(61_000));
      expect(result.current.isCategoryMuted(9)).toBe(false);
    } finally {
      vi.useRealTimers();
    }

    // A live message in a channel not known yet (guild 6 never opened) fetches the unread list
    // again, which says its category; only for a guild with a muted category.
    act(() => emit({ type: 'guild_category_mute', guildId: 6, categoryId: 12, muted: true, until: null }));
    fetchGuildUnread.mockClear();
    fetchGuildUnread.mockResolvedValueOnce([{ channel_id: 60, guild_id: 6, category_id: 12, count: 1, mentions: 0 }]);
    act(() => emit({ type: 'guild_message_new', guildId: 6, message: { id: 1, channel_id: 60, sender_id: 2 } }));
    expect(result.current.isMuted(60)).toBe(false);
    await waitFor(() => expect(result.current.isMuted(60)).toBe(true));
    expect(fetchGuildUnread).toHaveBeenCalledTimes(1);
    act(() => emit({ type: 'guild_message_new', guildId: 6, message: { id: 2, channel_id: 60, sender_id: 2 } }));
    act(() => emit({ type: 'guild_message_new', guildId: 5, message: { id: 3, channel_id: 59, sender_id: 2 } }));
    await new Promise((r) => setTimeout(r, 400));
    expect(fetchGuildUnread).toHaveBeenCalledTimes(1);
    expect(result.current.activeUnread.map((u) => u.channel_id)).not.toContain(60);

    // Leaving the guild forgets its category mutes.
    act(() => emit({ type: 'guild_category_mute', guildId: 5, categoryId: 9, muted: true, until: null }));
    act(() => emit({ type: 'guild_remove', guildId: 5 }));
    expect(result.current.categoryMutes).toEqual({ 12: { guildId: 6, until: null } });
  });
});

describe('useGuildList folders', () => {
  it('builds the rail from the folders, saves a new one and follows other devices', async () => {
    fetchGuildFolders.mockResolvedValueOnce([{ id: 9, name: 'Both', color: null, guildIds: [5, 6] }]);
    const { result } = renderHook(() => useGuildList({ userId: 1, activeChannelId: null }));
    await waitFor(() => expect(result.current.rail).toHaveLength(1));
    expect(result.current.rail[0]).toMatchObject({ type: 'folder', id: 9, name: 'Both' });
    expect(result.current.rail[0].guilds.map((g) => g.id)).toEqual([5, 6]);

    // Taken apart, the other way round.
    const [alpha, beta] = result.current.guilds;
    await act(() => result.current.saveRail([{ type: 'guild', id: 6, guild: beta }, { type: 'guild', id: 5, guild: alpha }]));
    expect(saveGuildOrder).toHaveBeenLastCalledWith([6, 5], []);
    expect(result.current.rail.map((i) => `${i.type}:${i.id}`)).toEqual(['guild:6', 'guild:5']);

    act(() => emit({ type: 'guild_order', guildIds: [5, 6], folders: [{ id: 4, name: null, color: 1, guildIds: [5, 6] }] }));
    expect(result.current.rail.map((i) => `${i.type}:${i.id}`)).toEqual(['folder:4']);
  });
});
