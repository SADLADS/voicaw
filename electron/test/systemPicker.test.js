import { describe, it, expect } from 'vitest';
import { readFileSync } from 'fs';
import { createRequire } from 'module';

const require = createRequire(import.meta.url);
const { usesSystemPicker, SYSTEM_PICKER_ARG } = require('../systemPicker.js');

const WAYLAND = { XDG_SESSION_TYPE: 'wayland', WAYLAND_DISPLAY: 'wayland-1' };
const uses = (changes = {}) => usesSystemPicker({ platform: 'linux', env: WAYLAND, ozonePlatform: 'wayland', ...changes });

describe('whether the system asks what to share (systemPicker.js)', () => {
    it('does when the app runs on Wayland', () => {
        expect(uses()).toBe(true);
    });

    it('doesn\'t on X11, or through XWayland (Gaming Mode too) in a Wayland session', () => {
        expect(uses({ ozonePlatform: 'x11', env: { XDG_SESSION_TYPE: 'x11', DISPLAY: ':0' } })).toBe(false);
        expect(uses({ ozonePlatform: 'x11' })).toBe(false);
        expect(uses({ ozonePlatform: '' })).toBe(false);
    });

    it('doesn\'t where Chromium wouldn\'t go through the portal, even on Wayland', () => {
        expect(uses({ env: { WAYLAND_DISPLAY: 'wayland-1' } })).toBe(false);
        expect(uses({ env: { XDG_SESSION_TYPE: 'tty', WAYLAND_DISPLAY: 'wayland-1' } })).toBe(false);
        expect(uses({ env: { XDG_SESSION_TYPE: 'wayland' } })).toBe(false);
    });

    it('doesn\'t on Windows or macOS', () => {
        expect(uses({ platform: 'win32' })).toBe(false);
        expect(uses({ platform: 'darwin' })).toBe(false);
    });

    it('is what the preload script looks for', () => {
        expect(readFileSync(new URL('../preload.js', import.meta.url), 'utf8')).toContain(`'${SYSTEM_PICKER_ARG}'`);
    });
});
