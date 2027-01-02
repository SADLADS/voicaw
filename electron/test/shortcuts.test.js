import { describe, it, expect, vi, beforeEach } from 'vitest';
import { readFileSync } from 'fs';
import { createRequire } from 'module';

const require = createRequire(import.meta.url);
const { createShortcuts, usesShortcutPortal, shortcutsNeedBinding, SHORTCUTS_NEED_BINDING_ARG } = require('../shortcuts.js');

const MUTE = 'Control+Alt+Shift+Delete';
const OVERLAY = 'CommandOrControl+Shift+O';
const checkOnly = ['toggleOverlay'];

// Electron's globalShortcut; `calls` is what was asked of it, in order.
let keys;
let calls;
let globalShortcut;
let onAction;
beforeEach(() => {
    keys = new Map();
    calls = [];
    globalShortcut = {
        register: (key, callback) => {
            calls.push(`+${key}`);
            if (key === 'bad') throw new Error('not an accelerator');
            if (key === 'taken' || keys.has(key)) return false;
            keys.set(key, callback);
            return true;
        },
        unregister: (key) => { calls.push(`-${key}`); keys.delete(key); },
        unregisterAll: () => { calls.push('-all'); keys.clear(); },
    };
    onAction = vi.fn();
});
const create = (portal) => createShortcuts({ globalShortcut, portal, onAction });

describe('global shortcuts through the portal (Wayland)', () => {
    it('never takes a key only to give it back', () => {
        const shortcuts = create(true);
        expect(shortcuts.apply({ toggleMute: null, toggleOverlay: OVERLAY }, { checkOnly })).toEqual([]);
        expect(calls).toEqual([]);
        shortcuts.apply({ toggleMute: MUTE, toggleOverlay: OVERLAY }, { checkOnly });
        expect(calls).toEqual([`+${MUTE}`]);
        keys.get(MUTE)();
        expect(onAction).toHaveBeenCalledWith('toggleMute');
    });

    it('leaves keys that stay alone, and adds new ones before releasing old ones', () => {
        const shortcuts = create(true);
        shortcuts.apply({ toggleMute: MUTE, toggleOverlay: OVERLAY }, { checkOnly });
        shortcuts.apply({ toggleMute: MUTE, toggleOverlay: OVERLAY });
        shortcuts.apply({ toggleMute: 'Control+M', toggleOverlay: OVERLAY });
        shortcuts.apply({ toggleMute: 'Control+M', toggleOverlay: OVERLAY }, { checkOnly });
        expect(calls).toEqual([`+${MUTE}`, '+Control+Shift+O', '+Control+M', `-${MUTE}`, '-Control+Shift+O']);
        expect([...keys.keys()]).toEqual(['Control+M']);
    });

    it('moves a key to another action', () => {
        const shortcuts = create(true);
        shortcuts.apply({ toggleMute: MUTE, toggleDeafen: null });
        shortcuts.apply({ toggleMute: null, toggleDeafen: MUTE });
        keys.get(MUTE)();
        expect(onAction.mock.calls).toEqual([['toggleDeafen']]);
    });

    it('says which keys it couldn\'t take, or are set twice', () => {
        expect(create(true).apply({ toggleMute: 'bad', toggleDeafen: 'Control+Shift+O', toggleOverlay: OVERLAY })).toEqual(['toggleOverlay', 'toggleMute']);
    });
});

describe('global shortcuts elsewhere', () => {
    it('replaces them all, and only checks the ones in checkOnly', () => {
        const shortcuts = create(false);
        expect(shortcuts.apply({ toggleMute: MUTE, toggleDeafen: 'taken', toggleOverlay: OVERLAY }, { checkOnly })).toEqual(['toggleDeafen']);
        expect(calls).toEqual(['-all', `+${MUTE}`, '+taken', `+${OVERLAY}`, `-${OVERLAY}`]);
        keys.get(MUTE)();
        expect(onAction).toHaveBeenCalledWith('toggleMute');
        expect(shortcuts.apply({ toggleMute: 'bad' })).toEqual(['toggleMute']);
        expect(keys.size).toBe(0);
    });
});

describe('where shortcuts go', () => {
    it('is the portal only for an app itself on Wayland', () => {
        expect(usesShortcutPortal({ platform: 'linux', ozonePlatform: 'wayland' })).toBe(true);
        expect(usesShortcutPortal({ platform: 'linux', ozonePlatform: 'x11' })).toBe(false);
        expect(usesShortcutPortal({ platform: 'win32', ozonePlatform: '' })).toBe(false);
    });

    it('needs the person to bind the keys on Hyprland', () => {
        const needs = (desktop, ozonePlatform = 'wayland') => shortcutsNeedBinding({ platform: 'linux', env: { XDG_CURRENT_DESKTOP: desktop }, ozonePlatform });
        expect(needs('Hyprland')).toBe(true);
        expect(needs('Hyprland', 'x11')).toBe(false);
        expect(needs('KDE')).toBe(false);
        expect(needs(undefined)).toBe(false);
        expect(readFileSync(new URL('../preload.js', import.meta.url), 'utf8')).toContain(`'${SHORTCUTS_NEED_BINDING_ARG}'`);
    });
});
