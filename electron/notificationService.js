// Whether this Linux desktop has a notification service that answers, asked without ever
// holding up the app.
//
// Electron shows and closes notifications through libnotify, whose D-Bus calls are synchronous:
// they run in the main process, and with no working service each waits out its timeout (measured
// with a service file that only sleeps: 125 s for show(), 25 s for close() once the daemon had
// died), the whole app frozen meanwhile. `Notification.isSupported()` doesn't make that call and
// says yes regardless. So notifications.js asks here before every show and close.
//
// The question is a real call (GetServerInformation), from another program that's killed after
// CHECK_MS: a name that can be started on demand may still never answer, and one nobody owns yet
// may be a daemon that starts when called. Any of TOOLS will do (systemd's, dbus's, GLib's); one
// that's missing or fails at once leaves it to the next, in what's left of CHECK_MS. None of them
// at all counts as no service: the page's own toasts are better than a possible freeze.
const CHECK_MS = 1000;
// After no answer, how long until it's asked again (a daemon may have started since).
const RETRY_MS = 30 * 1000;

const NAME = 'org.freedesktop.Notifications';
const OBJECT = '/org/freedesktop/Notifications';
const TOOLS = [
    ['busctl', ['--user', 'call', NAME, OBJECT, NAME, 'GetServerInformation']],
    ['dbus-send', ['--session', '--print-reply', `--dest=${NAME}`, OBJECT, `${NAME}.GetServerInformation`]],
    ['gdbus', ['call', '--session', '--dest', NAME, '--object-path', OBJECT, '--method', `${NAME}.GetServerInformation`]],
];

// `execFile` is child_process's.
function createNotificationService({ execFile, now = Date.now, log = () => {} }) {
    let checking = null;
    let retryAt = 0;
    let answered = null; // the last result, for the log

    // Resolves to 'ok', 'failed' (at once: missing, or an error) or 'timeout'.
    function ask([command, args], timeoutMs) {
        return new Promise((resolve) => {
            let child = null;
            // Our own timer rather than execFile's: it resolves even if the program won't die.
            const timer = setTimeout(() => {
                resolve('timeout');
                child?.kill('SIGKILL');
            }, timeoutMs);
            const done = (result) => {
                clearTimeout(timer);
                resolve(result);
            };
            try {
                child = execFile(command, args, (err) => done(err ? 'failed' : 'ok'));
            } catch {
                done('failed');
            }
        });
    }

    async function check() {
        const deadline = now() + CHECK_MS;
        for (const tool of TOOLS) {
            const left = deadline - now();
            if (left <= 0) return false;
            const result = await ask(tool, left);
            if (result !== 'failed') return result === 'ok';
        }
        return false;
    }

    return {
        // Resolves to whether the service just answered; never rejects. Calls at the same time
        // share one check.
        responds() {
            if (checking) return checking;
            if (now() < retryAt) return Promise.resolve(false);
            checking = check().then((ok) => {
                checking = null;
                retryAt = ok ? 0 : now() + RETRY_MS;
                if (ok !== answered) {
                    if (!ok) log('No notification service answered: showing notifications in the app');
                    else if (answered === false) log('The notification service answers again');
                }
                answered = ok;
                return ok;
            });
            return checking;
        },
    };
}

module.exports = { createNotificationService, CHECK_MS, RETRY_MS };
