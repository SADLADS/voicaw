// @vitest-environment jsdom
import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

const bridge = vi.hoisted(() => ({
  platform: 'linux',
  systemPicker: true,
  getScreenSound: vi.fn(),
  getScreenSources: vi.fn(),
  chooseScreenSource: vi.fn(),
}));
const app = vi.hoisted(() => ({ desktop: true }));
vi.mock('../../utils/desktop', () => ({
  get desktop() { return app.desktop ? bridge : null; },
  isDesktopApp: () => app.desktop,
}));
const start = vi.hoisted(() => vi.fn());
vi.mock('../../voice/voiceClient', () => ({ startScreenShare: start, stopScreenShare: vi.fn(), canShareScreen: () => true }));
vi.mock('../../hooks/useVoice', () => ({
  useVoice: () => ({ status: 'connected', channelId: 1, canStream: true, streaming: false, streamLimit: null }),
}));

import ScreenShareButton from './ScreenShareButton';

const open = () => {
  render(<ScreenShareButton />);
  fireEvent.click(screen.getByRole('button', { name: 'Share your screen' }));
};
const goLive = () => screen.getByRole('button', { name: 'Go Live' });

describe('ScreenShareButton', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    app.desktop = true;
    bridge.systemPicker = true;
    bridge.getScreenSound.mockResolvedValue({ canShareSound: true, soundFrom: 'device' });
    bridge.getScreenSources.mockResolvedValue({ canShareSound: true, soundFrom: 'device', sources: [] });
  });

  it('where the system asks (Wayland), goes live with the sound and never lists sources', async () => {
    open();
    expect((await screen.findByRole('checkbox', { name: /Share sound/ })).checked).toBe(true);
    expect(screen.getByText(/Your system asks/)).toBeTruthy();
    fireEvent.click(goLive());
    expect(start).toHaveBeenCalledTimes(1);
    expect(start).toHaveBeenCalledWith({ audio: true, soundFrom: 'device' });
    expect(bridge.getScreenSources).not.toHaveBeenCalled();
    expect(bridge.chooseScreenSource).not.toHaveBeenCalled();
    expect(screen.queryByRole('button', { name: 'Go Live' })).toBeNull();
  });

  it('there, leaves the sound out when unticked', async () => {
    open();
    fireEvent.click(await screen.findByRole('checkbox', { name: /Share sound/ }));
    fireEvent.click(goLive());
    expect(start).toHaveBeenCalledWith({ audio: false, soundFrom: 'device' });
  });

  it('there, offers no sound the system can\'t give, and still goes live if that isn\'t known', async () => {
    bridge.getScreenSound.mockRejectedValue(new Error('no'));
    open();
    expect(goLive().disabled).toBe(true);
    await waitFor(() => expect(goLive().disabled).toBe(false));
    expect(screen.queryByRole('checkbox')).toBeNull();
    fireEvent.click(goLive());
    expect(start).toHaveBeenCalledWith({ audio: false, soundFrom: null });
  });

  it('elsewhere in the desktop app, shows our own picker', async () => {
    bridge.systemPicker = false;
    open();
    expect(await screen.findByRole('tab', { name: 'Screens' })).toBeTruthy();
    expect(bridge.getScreenSources).toHaveBeenCalled();
    expect(bridge.getScreenSound).not.toHaveBeenCalled();
  });

  it('in a browser, leaves the sound to the browser', () => {
    app.desktop = false;
    open();
    expect(screen.getByText(/Your browser asks/)).toBeTruthy();
    expect(screen.queryByRole('checkbox')).toBeNull();
    fireEvent.click(goLive());
    expect(start).toHaveBeenCalledWith();
  });
});
