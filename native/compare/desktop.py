#!/usr/bin/env python3
"""What the app does outside its window, on a real desktop: Xfce's, in a container with a screen of its own.
  docker build -t voicaw-native-desktop native/compare/desktop
  cargo build -p voicaw-desktop --example desktop && cargo build -p voicaw-app
  compare/desktop.py <folder for the pictures>"""
import os, re, subprocess, sys, time
from pathlib import Path

INSIDE = 'VOICAW_INSIDE'
WIDTH, HEIGHT = 1000, 700


def outside(folder):
    native = Path(__file__).resolve().parent.parent
    folder = Path(folder).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    built = (native / 'target/debug').resolve()
    sys.exit(subprocess.run([
        'docker', 'run', '--rm', '--init', '--network', 'none', '--memory', '1g', '-u', 'someone',
        '-e', f'{INSIDE}=1', '-v', f'{Path(__file__).resolve()}:/check.py:ro',
        '-v', f'{built}/examples/desktop:/desktop:ro', '-v', f'{built}/voicaw:/voicaw:ro', '-v', f'{folder}:/pictures', 'voicaw-native-desktop',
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


PANEL = '''<?xml version="1.0" encoding="UTF-8"?>
<channel name="xfce4-panel" version="1.0">
  <property name="configver" type="int" value="2"/>
  <property name="panels" type="array"><value type="int" value="1"/>
    <property name="panel-1" type="empty">
      <property name="position" type="string" value="p=8;x=500;y=680"/>
      <property name="position-locked" type="bool" value="true"/>
      <property name="length" type="uint" value="100"/>
      <property name="size" type="uint" value="40"/>
      <property name="plugin-ids" type="array"><value type="int" value="1"/><value type="int" value="2"/><value type="int" value="3"/></property>
    </property>
  </property>
  <property name="plugins" type="empty">
    <property name="plugin-1" type="string" value="systray"/>
    <property name="plugin-2" type="string" value="separator"/>
    <property name="plugin-3" type="string" value="tasklist"/>
  </property>
</channel>'''


def colours(name, left, top, width, height):
    """What's in a part of a picture: the red, green and blue of each pixel."""
    data = subprocess.run(['convert', f'/pictures/desktop-{name}.png', '-crop', f'{width}x{height}+{left}+{top}', '+repage',
                           '-depth', '8', 'rgb:-'], capture_output=True, check=True).stdout
    return list(zip(data[::3], data[1::3], data[2::3]))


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


def tray(app):
    time.sleep(1.5)
    look('tray')
    red = lambda name: sum(r > 200 and g < 90 and b < 90 for r, g, b in colours(name, 0, 660, 60, 40))
    if red('tray'):
        sys.exit('FAIL no dot yet')
    app.tell('unread 3')
    time.sleep(1)
    look('unread')
    until('a dot on the icon in the tray', lambda: red('unread') > 10)
    ask('xdotool', 'mousemove', '20', '680', 'click', '1')
    until('a click on it opens', lambda: app.has_said('asked Open(None)'))
    ask('xdotool', 'mousemove', '20', '680', 'click', '3')
    time.sleep(1)
    look('menu')
    ask('xdotool', 'mousemove', '45', '642', 'click', '1')
    until('and Quit in its menu quits', lambda: app.has_said('asked Quit'))


def window():
    """The app's, if it's on screen."""
    found = ask('xdotool', 'search', '--onlyvisible', '--class', '^voicaw$').split()
    return next((it for it in found if 'IsViewable' in ask('xwininfo', '-id', it)), None)


def place():
    return [int(number) for number in re.findall(r'Absolute upper-left .:\s+(-?\d+)', ask('xwininfo', '-id', window()))]


def memory(process):
    return int(re.search(r'Pss:\s+(\d+)', Path(f'/proc/{process.pid}/smaps_rollup').read_text())[1]) // 1024


def shell():
    start = lambda *arguments: subprocess.Popen(['/voicaw', *arguments])
    icon = lambda button: ask('xdotool', 'mousemove', '20', '680', 'click', button)
    app = start()
    until('the app opens', window)
    app_window = window()
    icons = App()
    icons.tell(f'window {app_window}')
    icons.tell('unread 1')
    dotted = lambda: any(at.startswith('0xffed4245') or '4293739077' in at for at in ask('xprop', '-id', app_window, '32c', '_NET_WM_ICON').split(', '))
    until('a dot on its icon for the taskbar', dotted)
    icons.tell('')
    icons.process.wait(5)
    ask('xdotool', 'windowsize', app_window, '600', '450')
    ask('xdotool', 'windowmove', app_window, '130', '60')
    ask('xdotool', 'windowminimize', app_window)
    until("it's minimised", lambda: not window())
    if start().wait(5):
        sys.exit('FAIL the second one went wrong')
    until('starting it again brings it back', window)
    time.sleep(1)
    look('app')
    there, before = place(), memory(app)
    ask('xdotool', 'key', 'alt+F4')
    until('it closes', lambda: not window())
    time.sleep(1)
    print(f'       {before} MB with its window, {memory(app)} MB in the tray')
    icon('1')
    until('and opens from the tray', window)
    time.sleep(.5)
    if app.poll() is not None or place() != there:
        sys.exit(f'FAIL it was at {there}, and is at {place()}')
    icon('3')
    time.sleep(1)
    ask('xdotool', 'mousemove', '45', '642', 'click', '1')
    until('quits from the tray', lambda: app.poll() == 0)
    app = start('--hidden')
    time.sleep(2)
    if window() or app.poll() is not None:
        sys.exit('FAIL it was to start hidden')
    print(f"  ok   starts hidden ({memory(app)} MB)")
    if start().wait(5):
        sys.exit('FAIL the second one went wrong')
    until('starting it again opens it', window)
    app.terminate()
    app.wait(5)


def inside():
    os.environ.update(DISPLAY=':1', XDG_RUNTIME_DIR='/tmp')
    start = lambda *command: subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    start('Xvfb', ':1', '-screen', '0', f'{WIDTH}x{HEIGHT}x24')
    until('a screen', lambda: ask('xwininfo', '-root'))
    start('xfwm4', '--compositor=off')
    start('/usr/lib/x86_64-linux-gnu/xfce4/notifyd/xfce4-notifyd')
    settings = Path.home() / '.config/xfce4/xfconf/xfce-perchannel-xml'
    settings.mkdir(parents=True)
    (settings / 'xfce4-panel.xml').write_text(PANEL)
    start('xfce4-panel', '--disable-wm-check')
    time.sleep(1)
    app = App()
    tray(app)
    notifications(app)
    app.tell('')
    app.process.wait(5)
    shell()
    print('All fine.')


if INSIDE in os.environ:
    inside()
elif len(sys.argv) == 2:
    outside(sys.argv[1])
else:
    sys.exit(__doc__)
