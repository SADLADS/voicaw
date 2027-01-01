import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { createRequire } from 'module';
import { EventEmitter } from 'events';

const require = createRequire(import.meta.url);
const { execFile } = require('child_process');
const { createNotificationService, CHECK_MS, RETRY_MS } = require('../notificationService.js');
const { createNotifier } = require('../notifications.js');

afterEach(() => vi.useRealTimers());

describe('whether a notification service answers (notificationService.js)', () => {
    beforeEach(() => vi.useFakeTimers());

    // `answers`: what each program does: 'ok', 'error', 'missing', 'hangs' or 'throws'.
    function setUp(answers) {
        const children = [];
        const run = vi.fn((command, args, callback) => {
            const answer = answers[command];
            if (answer === 'throws') throw new Error('spawn failed');
            const child = { kill: vi.fn() };
            children.push(child);
            if (answer === 'ok') queueMicrotask(() => callback(null, 's "dunst"'));
            else if (answer !== 'hangs') queueMicrotask(() => callback(Object.assign(new Error(answer), { code: answer === 'missing' ? 'ENOENT' : 1 })));
            return child;
        });
        const log = vi.fn();
        return { run, children, log, service: createNotificationService({ execFile: run, log }) };
    }

    it('does when the call is answered, and is asked afresh each time', async () => {
        const { run, service, log } = setUp({ busctl: 'ok' });
        expect(await service.responds()).toBe(true);
        expect(await service.responds()).toBe(true);
        expect(run).toHaveBeenCalledTimes(2);
        // A real call, not whether the name is owned or could be started.
        expect(run.mock.calls[0][1]).toContain('GetServerInformation');
        expect(log).not.toHaveBeenCalled();
    });

    it("doesn't when nothing comes within the time, and the program is killed", async () => {
        const { run, children, service } = setUp({ busctl: 'hangs', 'dbus-send': 'ok' });
        let result;
        service.responds().then((ok) => { result = ok; });
        await vi.advanceTimersByTimeAsync(CHECK_MS - 1);
        expect(result).toBeUndefined();
        await vi.advanceTimersByTimeAsync(1);
        expect(result).toBe(false);
        expect(children[0].kill).toHaveBeenCalledWith('SIGKILL');
        // Out of time: the other programs aren't tried.
        expect(run).toHaveBeenCalledTimes(1);
    });

    it('tries the next program when one is missing or fails, within the same time', async () => {
        const first = setUp({ busctl: 'missing', 'dbus-send': 'throws', gdbus: 'ok' });
        expect(await first.service.responds()).toBe(true);
        expect(first.run.mock.calls.map(([command]) => command)).toEqual(['busctl', 'dbus-send', 'gdbus']);
        expect(await setUp({ busctl: 'missing', 'dbus-send': 'missing', gdbus: 'missing' }).service.responds()).toBe(false);
    });

    it('shares one check between calls at the same time', async () => {
        const { run, service } = setUp({ busctl: 'ok' });
        expect(await Promise.all([service.responds(), service.responds(), service.responds()])).toEqual([true, true, true]);
        expect(run).toHaveBeenCalledTimes(1);
    });

    it('after no answer, asks again only after a while, and finds a daemon started since', async () => {
        const answers = { busctl: 'hangs' };
        const { run, service, log } = setUp(answers);
        const first = service.responds();
        await vi.advanceTimersByTimeAsync(CHECK_MS);
        expect(await first).toBe(false);
        answers.busctl = 'ok';
        await vi.advanceTimersByTimeAsync(RETRY_MS - 1);
        expect(await service.responds()).toBe(false);
        expect(run).toHaveBeenCalledTimes(1);
        await vi.advanceTimersByTimeAsync(1);
        expect(await service.responds()).toBe(true);
        expect(run).toHaveBeenCalledTimes(2);
        expect(log).toHaveBeenCalledTimes(2);
    });

    it('a real program that hangs is given up on in time, the event loop free meanwhile', async () => {
        vi.useRealTimers();
        let child;
        const service = createNotificationService({
            execFile: (command, args, callback) => { child = execFile('sleep', ['60'], callback); return child; },
        });
        let ticks = 0;
        const ticking = setInterval(() => { ticks += 1; }, 20);
        const start = Date.now();
        expect(await service.responds()).toBe(false);
        clearInterval(ticking);
        expect(Date.now() - start).toBeLessThan(CHECK_MS + 1000);
        expect(ticks).toBeGreaterThan(5);
        await vi.waitFor(() => expect(child.signalCode).toBe('SIGKILL'));
    });
});

describe('showing notifications (notifications.js)', () => {
    function setUp({ service, supported = true } = {}) {
        const shown = [];
        class Notification extends EventEmitter {
            static isSupported = () => supported;
            constructor(options) {
                super();
                this.options = options;
                this.close = vi.fn(() => this.emit('close'));
            }
            show() { shown.push(this); }
        }
        const showInApp = vi.fn();
        const closeInApp = vi.fn();
        const onClick = vi.fn();
        const notifier = createNotifier({ onClick, service, showInApp, closeInApp, Notification, nativeImage: { createFromDataURL: (url) => url } });
        return { notifier, shown, showInApp, closeInApp, onClick };
    }
    const answering = (ok) => ({ responds: vi.fn(async () => ok) });

    it('without a check (Windows, macOS) goes straight to the system', () => {
        const { notifier, shown, showInApp, closeInApp, onClick } = setUp();
        notifier.show({ title: 'Alice', body: 'hi', url: '/dm/2', tag: 'dm-2' });
        expect(shown).toHaveLength(1);
        expect(shown[0].options).toMatchObject({ title: 'Alice', body: 'hi', silent: true });
        shown[0].emit('click');
        expect(onClick).toHaveBeenCalledWith('/dm/2');
        notifier.show({ title: 'Alice', body: 'again', tag: 'dm-2' });
        expect(shown[0].close).toHaveBeenCalled();
        notifier.close('dm-2');
        expect(shown[1].close).toHaveBeenCalledTimes(1);
        expect(showInApp).not.toHaveBeenCalled();
        expect(closeInApp).not.toHaveBeenCalled();
        const unsupported = setUp({ supported: false });
        unsupported.notifier.show({ title: 'Alice' });
        expect(unsupported.shown).toHaveLength(0);
        expect(unsupported.showInApp).not.toHaveBeenCalled();
    });

    it('uses the system when its service answers', async () => {
        const { notifier, shown, showInApp, closeInApp } = setUp({ service: answering(true) });
        await notifier.show({ title: 'Alice', tag: 'dm-2' });
        expect(shown).toHaveLength(1);
        expect(showInApp).not.toHaveBeenCalled();
        // One shown in the app before the service came back.
        expect(closeInApp).toHaveBeenCalledWith('dm-2');
        await notifier.close('dm-2');
        expect(shown[0].close).toHaveBeenCalledTimes(1);
    });

    it("shows it in the app when the service doesn't answer, or there's no libnotify", async () => {
        for (const options of [{ service: answering(false) }, { service: answering(true), supported: false }]) {
            const { notifier, shown, showInApp } = setUp(options);
            await notifier.show({ title: 'Alice', body: 'hi', url: '/dm/2', tag: 'dm-2' });
            expect(shown).toHaveLength(0);
            expect(showInApp).toHaveBeenCalledWith({ title: 'Alice', body: 'hi', url: '/dm/2', icon: null, tag: 'dm-2' });
        }
    });

    it("never closes a system notification while the service doesn't answer", async () => {
        const service = answering(true);
        const { notifier, shown, closeInApp } = setUp({ service });
        await notifier.show({ title: 'Alice', tag: 'dm-2' });
        await notifier.show({ title: 'Bob', tag: 'dm-3' });
        service.responds.mockResolvedValue(false);
        await notifier.close('dm-2');
        await notifier.show({ title: 'Bob', body: 'again', tag: 'dm-3' }); // replaces one
        expect(shown[0].close).not.toHaveBeenCalled();
        expect(shown[1].close).not.toHaveBeenCalled();
        expect(closeInApp).toHaveBeenCalledWith('dm-2');
    });

    it('drops one whose chat was read, or that was replaced, before the answer', async () => {
        let answer;
        const service = { responds: () => new Promise((resolve) => { answer = resolve; }) };
        const { notifier, shown, showInApp } = setUp({ service });
        const read = notifier.show({ title: 'Alice', tag: 'dm-2' });
        notifier.close('dm-2');
        answer(true);
        await read;
        expect(shown).toHaveLength(0);

        const both = { responds: vi.fn(async () => false) };
        const second = setUp({ service: both });
        await Promise.all([second.notifier.show({ title: 'old', tag: 'dm-2' }), second.notifier.show({ title: 'new', tag: 'dm-2' })]);
        expect(second.showInApp.mock.calls.map(([n]) => n.title)).toEqual(['new']);
        expect(showInApp).not.toHaveBeenCalled();
    });
});
