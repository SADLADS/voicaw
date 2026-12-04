import { describe, it, expect, vi } from 'vitest';

const store = new Map();
vi.mock('./settingsStore', () => ({
  getSetting: vi.fn(async (name) => store.get(name) ?? null),
  setSetting: vi.fn(async (name, value) => { store.set(name, value); }),
}));

import { CALL_ACTION_VALID_MS, savePendingCallAction, takePendingCallAction } from './callNotificationActions';

describe('a call notification button saved for the app to do', () => {
  it('is done once', async () => {
    await savePendingCallAction('answer', 'c1', 1000);
    expect(await takePendingCallAction(2000)).toEqual({ action: 'answer', callId: 'c1' });
    expect(await takePendingCallAction(2000)).toBeNull();
  });

  it('is dropped once too old (the app started long after, or Android handed an old start over)', async () => {
    await savePendingCallAction('decline', 'c2', 1000);
    expect(await takePendingCallAction(1000 + CALL_ACTION_VALID_MS + 1)).toBeNull();
    expect(await takePendingCallAction(1000)).toBeNull();
  });

  it('ignores anything that is not answer or decline', async () => {
    store.set('pendingCallAction', { action: 'hangUp', callId: 'c3', until: Infinity });
    expect(await takePendingCallAction()).toBeNull();
  });
});
