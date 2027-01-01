// System notifications for the desktop app. The page gets them over the websocket (whatever
// would be a web push, see server/push.js), works out the text (decrypting DM previews on the
// device, as the service worker does) and hands them here. One per `tag`: a newer one
// replaces the last, and reading that chat anywhere takes it down (`close`). Clicking one opens the window on its chat. They're silent: the page
// plays the app's own sounds (client sounds/), which the user can turn off there.
//
// On Linux the system's calls can freeze the app (notificationService.js), so there each one waits
// for the service to have just answered; when it doesn't, the page shows the notification itself.
const electron = require('electron');

const MAX_TITLE = 200;
const MAX_BODY = 500;
const MAX_ICON_DATA_URL = 2 * 1024 * 1024;

// The notification's fields from the page, checked (it's page input to the main process).
function cleanNotification(input) {
    if (!input || typeof input !== 'object') return null;
    const text = (value, max) => (typeof value === 'string' ? value.slice(0, max) : '');
    const title = text(input.title, MAX_TITLE) || 'Voicaw';
    const url = typeof input.url === 'string' && input.url.startsWith('/') && !input.url.startsWith('//') ? input.url : '/';
    const icon = typeof input.icon === 'string' && input.icon.startsWith('data:image/') && input.icon.length <= MAX_ICON_DATA_URL
        ? input.icon : null;
    return {
        title,
        body: text(input.body, MAX_BODY),
        url,
        icon,
        tag: typeof input.tag === 'string' ? input.tag.slice(0, 100) : null,
    };
}

// `service` (notificationService.js) is Linux's only; without it every call goes straight to the
// system. `showInApp(notification)` and `closeInApp(tag)` are the page's toasts, used with it.
// `Notification` and `nativeImage` are for tests (Electron's otherwise).
function createNotifier({
    onClick, service = null, showInApp = () => {}, closeInApp = () => {},
    Notification = electron.Notification, nativeImage = electron.nativeImage,
}) {
    const byTag = new Map();
    // Linux: the newest notification of each tag still waiting for the service's answer.
    const waiting = new Map();

    function showNative(n) {
        if (n.tag) byTag.get(n.tag)?.close();
        const notification = new Notification({
            title: n.title,
            body: n.body,
            icon: n.icon ? nativeImage.createFromDataURL(n.icon) : undefined,
            silent: true,
        });
        notification.on('click', () => onClick(n.url));
        notification.on('close', () => {
            if (n.tag && byTag.get(n.tag) === notification) byTag.delete(n.tag);
        });
        if (n.tag) byTag.set(n.tag, notification);
        notification.show();
    }

    async function showOnceAnswered(n) {
        if (n.tag) waiting.set(n.tag, n);
        const ok = await service.responds();
        if (n.tag) {
            // Replaced by a newer one, or its chat was read, meanwhile.
            if (waiting.get(n.tag) !== n) return;
            waiting.delete(n.tag);
        }
        if (ok && Notification.isSupported()) {
            if (n.tag) closeInApp(n.tag);
            showNative(n);
        } else {
            // (The last one went with its service.)
            if (n.tag) byTag.delete(n.tag);
            showInApp(n);
        }
    }

    function show(input) {
        const n = cleanNotification(input);
        if (!n) return undefined;
        if (service) return showOnceAnswered(n);
        if (Notification.isSupported()) showNative(n);
        return undefined;
    }

    function close(tag) {
        if (typeof tag !== 'string') return undefined;
        const notification = byTag.get(tag);
        byTag.delete(tag);
        if (!service) {
            notification?.close();
            return undefined;
        }
        waiting.delete(tag);
        closeInApp(tag);
        return notification && service.responds().then((ok) => { if (ok) notification.close(); });
    }

    return { show, close };
}

module.exports = { createNotifier, cleanNotification };
