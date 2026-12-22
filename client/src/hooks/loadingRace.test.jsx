// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderHook, act, waitFor } from '@testing-library/react';

// A message that comes while a group's or a bot conversation's first page is loading (see
// useCatchUp; useChannel's and useConversation's are in their own tests).
let emitGroup;
let emitBot;
vi.mock('../utils/ws-client', () => ({
  onGroupEvent: vi.fn((listener) => { emitGroup = listener; return () => {}; }),
  onBotDmEvent: vi.fn((listener) => { emitBot = listener; return () => {}; }),
  setActiveChat: vi.fn(),
}));
vi.mock('../services/botDmService', () => ({
  fetchBotDmMessages: vi.fn(), markBotDmRead: vi.fn(async () => null),
  sendBotDmMessage: vi.fn(), editBotDmMessage: vi.fn(), deleteBotDmMessage: vi.fn(),
}));
vi.mock('../services/groupService', async (original) => ({
  ...Object.fromEntries(Object.keys(await original()).map((name) => [name, vi.fn()])),
  markGroupRead: vi.fn(async () => null),
}));
vi.mock('../services/groupKeys', () => ({ openGroup: vi.fn() }));
vi.mock('../services/groupCrypto', async (original) => ({
  ...(await original()),
  decryptGroupMessage: vi.fn(async (content) => ({ text: content, signed: true, verified: true, sent: null })),
}));
vi.mock('./useOfflineChat', () => ({ useOfflineChat: vi.fn() }));

import { useBotDm } from './useBotDm';
import { useGroupConversation } from './useGroupConversation';
import { fetchBotDmMessages } from '../services/botDmService';
import { fetchGroupMessages } from '../services/groupService';
import { openGroup } from '../services/groupKeys';

const GROUP = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
const user = { id: 1, username: 'me' };
const row = (id, content) => ({ id, group_id: GROUP, dm_id: 4, sender_id: 2, epoch: 1, content, plaintext: content, timestamp: id * 100, reactions: [] });

beforeEach(() => {
  vi.clearAllMocks();
  fetchGroupMessages.mockReset();
  fetchBotDmMessages.mockReset();
  openGroup.mockResolvedValue({ keys: new Map([[1, 'key']]), log: { identityKeys: new Map([[2, 'identity']]), records: [] }, detail: { users: [] }, problems: [] });
});

const cases = [
  ['a group', fetchGroupMessages, () => useGroupConversation({ groupId: GROUP, user }), () => emitGroup({ type: 'group_message_new', groupId: GROUP, message: row(2, 'meanwhile') })],
  ['a bot conversation', fetchBotDmMessages, () => useBotDm({ dmId: 4, user }), () => emitBot({ type: 'bot_dm_message_new', dmId: 4, message: row(2, 'meanwhile') })],
];

describe.each(cases)('while %s is loading', (name, fetchPage, hook, emit) => {
  it('keeps a message that came before the first page did', async () => {
    let answer;
    fetchPage.mockImplementationOnce(() => new Promise((resolve) => { answer = resolve; }));
    fetchPage.mockResolvedValueOnce([row(1, 'first'), row(2, 'meanwhile')]);
    const { result } = renderHook(hook);
    await waitFor(() => expect(answer).toBeTruthy());
    await act(async () => emit());
    await act(async () => answer([row(1, 'first')]));
    await waitFor(() => expect(result.current.messages.map((m) => m.plaintext)).toEqual(['first', 'meanwhile']));
  });

  it("doesn't fetch twice when nothing came", async () => {
    fetchPage.mockResolvedValue([row(1, 'first')]);
    const { result } = renderHook(hook);
    await waitFor(() => expect(result.current.messages).toHaveLength(1));
    await act(async () => {});
    expect(fetchPage).toHaveBeenCalledTimes(1);
  });
});
