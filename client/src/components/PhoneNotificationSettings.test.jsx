// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';

vi.mock('../utils/api', () => ({ default: { put: vi.fn(async (_url, changes) => ({ data: changes })), get: vi.fn() } }));

import api from '../utils/api';
import PhoneNotificationSettings from './PhoneNotificationSettings';

describe('PhoneNotificationSettings', () => {
  it('is 5 minutes until changed, and saves the choice to the account', async () => {
    render(<PhoneNotificationSettings />);
    const select = screen.getByLabelText(/Time away from your computer/);
    expect(select).toHaveValue('5');
    expect(select.options).toHaveLength(10);
    fireEvent.change(select, { target: { value: '1' } });
    await waitFor(() => expect(api.put).toHaveBeenCalledWith('/preferences', { phonePushMinutes: 1 }));
    expect(select).toHaveValue('1');
  });
});
