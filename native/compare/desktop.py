#!/usr/bin/env python3
"""What the app does outside its window, on a real desktop: Xfce's, in a container with a screen of its own.
  docker build -t voicaw-native-desktop native/compare/desktop
  cargo build -p voicaw-desktop --example desktop && cargo build -p voicaw-app
  compare/desktop.py <folder for the pictures>"""
import json, os, re, subprocess, sys, time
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
            said = Path('/tmp/said')
            sys.exit(f'FAIL {what}. The app said:\n{said.read_text() if said.exists() else None}')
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
    def __init__(self, said='/tmp/said'):
        self.said = Path(said)
        self.process = subprocess.Popen(['/desktop'], stdin=subprocess.PIPE, stdout=self.said.open('w'), text=True)

    def tell(self, line):
        print(line, file=self.process.stdin, flush=True)

    def has_said(self, line):
        return line in self.said.read_text().splitlines()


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


def keys(app):
    said = lambda: Path('/tmp/said').read_text().splitlines()
    heard = lambda: [line[6:] for line in said() if line.startswith('heard ')]
    key = lambda what, *names: ask('xdotool', what, *names)
    app.tell('shortcuts mute=Control+Shift+M deafen=F9 workspace=Control+F5 free?=Alt+Shift+F9')
    until('says which Xfce has', lambda: 'missing ["workspace"]' in said())
    key('key', 'ctrl+shift+m')
    until('hears a shortcut', lambda: heard() == ['Shortcut("mute")'])
    key('key', 'Caps_Lock', 'Num_Lock', 'ctrl+shift+m', 'Caps_Lock', 'Num_Lock')
    until('with Caps Lock and Num Lock too', lambda: len(heard()) == 2)
    for others in ('m', 'ctrl+m', 'ctrl+shift+alt+m', 'alt+shift+F9'):
        key('key', others)
    key('keydown', 'F9')
    # Longer than keys take to repeat.
    time.sleep(1)
    key('keyup', 'F9')
    key('key', 'F9')
    until('once for each press, and no others', lambda: heard()[2:] == ['Shortcut("deafen")'] * 2)
    other = App('/tmp/said2')
    other.tell('shortcuts mute=Control+Shift+M free=Alt+Shift+F9')
    until('another of ours has what it only tried', lambda: other.has_said('missing ["mute"]'))
    app.tell('shortcuts ')
    until('and gives them back', lambda: 'missing []' in said())
    other.tell('shortcuts mute=Control+Shift+M')
    until('for another app', lambda: other.has_said('missing []'))
    other.tell('')
    other.process.wait(5)

    count = len(heard())
    app.tell('hold KeyV')
    until('listens for a key', lambda: 'holds KeyV true' in said())
    key('key', 'b')
    key('keydown', 'v')
    until('hears it go down', lambda: heard()[count:] == ['Held(true)'])
    time.sleep(1)
    key('keyup', 'v')
    until('and up', lambda: heard()[count:] == ['Held(true)', 'Held(false)'])
    # Another layout: the same key, whatever's on it now.
    subprocess.run(['setxkbmap', 'ru'], check=True)
    key('key', 'Cyrillic_em')
    until('on a Russian keyboard too', lambda: len(heard()) == count + 4)
    subprocess.run(['setxkbmap', 'us'], check=True)
    for name, pressed in {'ControlRight': 'Control_R', 'Backquote': 'grave', 'PrintScreen': 'Print', 'ArrowUp': 'Up',
                          'MetaLeft': 'Super_L', 'NumpadDivide': 'KP_Divide', 'Delete': 'Delete', 'F12': 'F12'}.items():
        count = len(heard())
        app.tell(f'hold {name}')
        until(f'listens for {name}', lambda: f'holds {name} true' in said())
        key('key', pressed)
        until('and hears it', lambda: heard()[count:] == ['Held(true)', 'Held(false)'])
    count = len(heard())
    app.tell('hold Mouse4')
    until('listens for a button', lambda: 'holds Mouse4 true' in said())
    key('click', '8')
    key('click', '9')
    until('and hears it', lambda: heard()[count:] == ['Held(true)', 'Held(false)'])
    key('mousedown', '8')
    until('down', lambda: len(heard()) == count + 3)
    app.tell('hold ')
    until('which ends when nobody listens any more', lambda: heard()[-1] == 'Held(false)')
    key('mouseup', '8')
    time.sleep(.3)
    if len(heard()) != count + 4:
        sys.exit('FAIL it heard more')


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
    maximised = lambda: 'MAXIMIZED_VERT' in ask('xprop', '-id', window() or 'none', '_NET_WM_STATE')
    ask('xdotool', 'key', 'alt+F10')
    until("it's maximised", maximised)
    ask('xdotool', 'key', 'alt+F4')
    until('closes so', lambda: not window())
    icon('1')
    until('and opens so', lambda: window() and maximised())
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


def size():
    return [int(number) for number in re.findall(r'(?:Width|Height):\s+(\d+)', ask('xwininfo', '-id', window()))]


def drag(start, end, follows):
    """From one place to another, waiting on the way until the window manager has taken it over: a window that's moved is
    as far behind from then on. `follows`: whether it has."""
    ask('xdotool', 'mousemove', *map(str, start), 'mousedown', '1')
    way = [b - a for a, b in zip(start, end)]
    first = [a + (b > 0) * 4 - (b < 0) * 4 for a, b in zip(start, way)]
    ask('xdotool', 'mousemove', *map(str, first))
    time.sleep(1.5)
    ask('xdotool', 'mousemove', *[str(a + b) for a, b in zip(first, way)])
    if follows:
        until('  it follows', follows)
    else:
        time.sleep(1)
    ask('xdotool', 'mouseup', '1')


def title_bar():
    """Ours, in the place of the window manager's."""
    settings = Path.home() / '.local/share/voicaw/settings.json'
    start = lambda: subprocess.Popen(['/voicaw'])
    ask('xdotool', 'mousemove', '5', '5')
    maximised = lambda: 'MAXIMIZED_VERT' in ask('xprop', '-id', window() or 'none', '_NET_WM_STATE')
    settings.unlink(missing_ok=True)
    app = start()
    until('it opens for the first time', window)
    ask('xdotool', 'windowsize', window(), '600', '400')
    ask('xdotool', 'windowmove', window(), '100', '100')
    until('where it was put', lambda: place() == [100, 100] and size() == [600, 400])
    if ask('xprop', '-id', window(), '_NET_FRAME_EXTENTS').split('= ')[-1].strip() != '0, 0, 0, 0':
        sys.exit('FAIL it has a frame of the window manager too')
    drag((250, 116), (330, 176), lambda: place() == [180, 160])
    until('its title bar moves it', lambda: place() == [180, 160])
    drag((250, 300), (330, 360), None)
    if place() != [180, 160]:
        sys.exit('FAIL the page moves it too')
    drag((779, 400), (829, 400), lambda: size() == [654, 400])
    until('its right edge makes it wider', lambda: size() == [654, 400] and place() == [180, 160])
    drag((181, 161), (161, 141), lambda: size() == [678, 424])
    until('its corner makes it bigger', lambda: size() == [678, 424] and place() == [156, 136])
    ask('xdotool', 'mousemove', '300', '152', 'click', '--repeat', '2', '--delay', '60', '1')
    until('a double click maximises it', maximised)
    time.sleep(.5)
    look('maximised')
    ask('xdotool', 'mousemove', str(WIDTH - 66), '16', 'click', '1')
    until('and its button makes it as it was', lambda: not maximised() and size() == [678, 424])
    button = lambda from_right: ask('xdotool', 'mousemove', str(place()[0] + size()[0] - from_right), str(place()[1] + 16), 'click', '1')
    button(110)
    until('minimises', lambda: not window())
    start().wait(5)
    until('comes back', window)
    button(22)
    until('closes', lambda: not window())
    app.terminate()
    app.wait(5)
    app = start()
    until('opens where it was, started again', lambda: window() and size() == [678, 424] and place() == [156, 136])
    app.terminate()
    app.wait(5)
    kept = json.loads(settings.read_text())
    for theme, language in [('dark', 'en-GB'), ('light', 'ru'), ('familiar', 'ja'), ('halloween', 'th'), ('christmas', None), ('slack', None)]:
        settings.write_text(json.dumps({**kept, 'theme': theme, 'language': language, 'seasons_are_off': True}))
        app = start()
        until(f'opens in {theme}', window)
        ask('xdotool', 'mousemove', '808', '156')
        time.sleep(1)
        look(f'theme-{theme}')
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
    keys(app)
    app.tell('')
    app.process.wait(5)
    shell()
    # With a compositor, as most have: without one the app gets the window manager's title bar.
    start('xfwm4', '--replace', '--compositor=on')
    time.sleep(2)
    title_bar()
    print('All fine.')


if INSIDE in os.environ:
    inside()
elif len(sys.argv) == 2:
    outside(sys.argv[1])
else:
    sys.exit(__doc__)
