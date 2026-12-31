import { describe, it, expect } from 'vitest';
import { createRequire } from 'module';

const require = createRequire(import.meta.url);
const { systemIdle } = require('../idle.js');

const monitor = (seconds, state = 'active') => ({ getSystemIdleTime: () => seconds, getSystemIdleState: () => state });

describe('systemIdle (idle.js)', () => {
    it('says how long, and whether the computer is locked', () => {
        expect(systemIdle(monitor(12), { platform: 'win32', env: {} })).toEqual({ seconds: 12, locked: false });
        expect(systemIdle(monitor(12, 'locked'), { platform: 'darwin', env: {} })).toEqual({ seconds: 12, locked: true });
        expect(systemIdle(monitor(3), { platform: 'linux', env: { XDG_SESSION_TYPE: 'x11' } })).toEqual({ seconds: 3, locked: false });
    });

    it('is null where it cannot tell', () => {
        expect(systemIdle(monitor(0), { platform: 'linux', env: { XDG_SESSION_TYPE: 'wayland' } })).toBe(null);
        expect(systemIdle(monitor(-1), { platform: 'win32', env: {} })).toBe(null);
        expect(systemIdle({ getSystemIdleTime() { throw new Error('no'); } }, { platform: 'win32', env: {} })).toBe(null);
    });
});
