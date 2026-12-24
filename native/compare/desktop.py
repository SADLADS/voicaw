#!/usr/bin/env python3
"""What the app does outside its window, on a real desktop: Xfce's, in a container with a screen of its own.
  docker build -t voicaw-native-desktop native/compare/desktop
  cargo build -p voicaw-desktop --example desktop
  compare/desktop.py <folder for the pictures>"""
import os, subprocess, sys, time
from pathlib import Path

INSIDE = 'VOICAW_INSIDE'
WIDTH, HEIGHT = 800, 500


def outside(folder):
    native = Path(__file__).resolve().parent.parent
    folder = Path(folder).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    program = (native / 'target/debug/examples/desktop').resolve()
    sys.exit(subprocess.run([
        'docker', 'run', '--rm', '--init', '--network', 'none', '--memory', '1g', '-u', 'someone',
        '-e', f'{INSIDE}=1', '-e', 'HOME=/tmp', '-v', f'{Path(__file__).resolve()}:/check.py:ro',
        '-v', f'{program}:/desktop:ro', '-v', f'{folder}:/pictures', 'voicaw-native-desktop',
        'dbus-run-session', 'python3', '/check.py']).returncode)


def until(what, there, within=10):
    end = time.monotonic() + within
    while not there():
        if time.monotonic() > end:
            look('wrong')
            sys.exit(f'FAIL {what}')
        time.sleep(.1)
    print(f'  ok   {what}', flush=True)


def ask(*command):
    return subprocess.run(command, capture_output=True, text=True).stdout


def look(name):
    subprocess.run(['import', '-window', 'root', f'/pictures/desktop-{name}.png'], check=True)


class App:
    def __init__(self):
        self.said = open('/tmp/said', 'w+')
        self.process = subprocess.Popen(['/desktop'], stdin=subprocess.PIPE, stdout=self.said, text=True)

    def tell(self, line):
        print(line, file=self.process.stdin, flush=True)

    def has_said(self, line):
        return line in Path('/tmp/said').read_text().splitlines()


def notifications(app):
    windows = lambda: [window for window in ask('xdotool', 'search', '--onlyvisible', '--class', 'xfce4-notifyd').split()
                       if 'IsViewable' in ask('xwininfo', '-id', window)]
    app.tell('notify one')
    until('a notification shows', lambda: len(windows()) == 1)
    app.tell('notify two')
    until('and another', lambda: len(windows()) == 2)
    time.sleep(1)
    look('notifications')
    app.tell('notify two')
    time.sleep(1)
    until('a newer one takes its place', lambda: len(windows()) == 2)
    app.tell('close one')
    until("one's taken down", lambda: len(windows()) == 1)
    # The button: a click elsewhere only takes it down here.
    ask('xdotool', 'mousemove', '--window', windows()[0], '165', '95', 'click', '1')
    until('says which was clicked', lambda: app.has_said('clicked /two'))
    until('which goes away', lambda: not windows())


def inside():
    os.environ.update(DISPLAY=':1', XDG_RUNTIME_DIR='/tmp')
    start = lambda *command: subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    start('Xvfb', ':1', '-screen', '0', f'{WIDTH}x{HEIGHT}x24')
    until('a screen', lambda: ask('xwininfo', '-root'))
    start('xfwm4', '--compositor=off')
    start('/usr/lib/x86_64-linux-gnu/xfce4/notifyd/xfce4-notifyd')
    time.sleep(1)
    app = App()
    notifications(app)
    print('All fine.')


if INSIDE in os.environ:
    inside()
elif len(sys.argv) == 2:
    outside(sys.argv[1])
else:
    sys.exit(__doc__)
