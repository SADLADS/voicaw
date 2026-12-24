#!/usr/bin/env python3
"""The overlay over something that fills the screen, as a game does, on X11 (Xfce) and Wayland (Sway):
  docker build -t voicaw-native-desktop native/compare/desktop
  cargo build -p voicaw-app --example overlay
  compare/overlay.py <folder for the pictures>"""
import os, socket, struct, subprocess, sys, time
from pathlib import Path

INSIDE = 'VOICAW_INSIDE'
WIDTH, HEIGHT = 1000, 700
GAME, HALF = (32, 96, 192), (143, 48, 96)
# In the overlay's solid part and in its empty one: 200 by 80, 16 from the corner.
SOLID, EMPTY = (850, 615), (850, 675)
# Where it's clicked, as the pointer would be in the picture.
CLICK = (950, 615)


def outside(folder):
    native = Path(__file__).resolve().parent.parent
    folder = Path(folder).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    example = (native / 'target/debug/examples/overlay').resolve()
    if not example.is_file():
        sys.exit(f'Not built: {example}')
    both = [subprocess.Popen([
        'docker', 'run', '--rm', '--init', '--network', 'none', '--memory', '1g', '-u', 'someone', '-e', f'{INSIDE}={kind}',
        '-v', f'{Path(__file__).resolve()}:/check.py:ro', '-v', f'{example}:/overlay:ro', '-v', f'{folder}:/pictures',
        'voicaw-native-desktop', 'dbus-run-session', 'python3', '/check.py']) for kind in ('x11', 'wayland')]
    sys.exit(max(one.wait() for one in both))


def run(*command):
    return subprocess.run(command, capture_output=True, text=True).stdout


class X11:
    def start(self):
        os.environ.update(DISPLAY=':1', XDG_RUNTIME_DIR='/tmp')
        quiet = {'stdout': subprocess.DEVNULL, 'stderr': subprocess.DEVNULL}
        subprocess.Popen(['Xvfb', ':1', '-screen', '0', f'{WIDTH}x{HEIGHT}x24'], **quiet)
        until('a screen', lambda: run('xwininfo', '-root'))
        subprocess.Popen(['xfwm4', '--compositor=on'], **quiet)
        time.sleep(1)

    def picture(self, to):
        run('import', '-window', 'root', to)

    def click(self, x, y):
        run('xdotool', 'mousemove', str(x), str(y), 'click', '1')

    def key(self, key):
        run('xdotool', 'key', key)


class Mouse:
    """One that stays: Sway without a screen has none, and tools that make one for each click are gone too soon."""
    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(f'/tmp/{os.environ["WAYLAND_DISPLAY"]}')
        self.ask(1, 1, struct.pack('=I', 2))
        time.sleep(.3)
        said, name = self.socket.recv(1 << 16), b'zwlr_virtual_pointer_manager_v1\0'
        at = said.index(name)
        number = struct.unpack('=I', said[at - 8:at - 4])[0]
        self.ask(2, 0, struct.pack('=II', number, len(name)) + name + struct.pack('=II', 1, 3))
        self.ask(3, 0, struct.pack('=II', 0, 4))

    def ask(self, thing, what, arguments=b''):
        self.socket.sendall(struct.pack('=IHH', thing, what, 8 + len(arguments)) + arguments)

    def click(self, x, y):
        self.ask(4, 1, struct.pack('=IIIII', 0, x, y, WIDTH, HEIGHT))
        self.ask(4, 4)
        for down in (1, 0):
            time.sleep(.03)
            self.ask(4, 2, struct.pack('=III', 0, 272, down))
            self.ask(4, 4)


class Wayland:
    def start(self):
        os.environ.update(XDG_RUNTIME_DIR='/tmp', WLR_BACKENDS='headless', WLR_RENDERER='pixman', WLR_LIBINPUT_NO_DEVICES='1')
        os.environ.pop('DISPLAY', None)
        Path('/tmp/sway').write_text(f'output HEADLESS-1 resolution {WIDTH}x{HEIGHT}\nseat seat0 fallback true\n')
        subprocess.Popen(['sway', '-c', '/tmp/sway'], stdout=subprocess.DEVNULL, stderr=open('/tmp/sway.log', 'w'))
        there = lambda pattern: next((str(it) for it in Path('/tmp').glob(pattern)), None)
        until('a screen', lambda: there('sway-ipc.*.sock') and there('wayland-?'))
        os.environ.update(SWAYSOCK=there('sway-ipc.*.sock'), WAYLAND_DISPLAY=Path(there('wayland-?')).name)
        self.mouse = Mouse()

    def picture(self, to):
        run('grim', to)

    def click(self, x, y):
        self.mouse.click(x, y)

    def key(self, key):
        # Between the keyboard's coming and the key, for the app to see it.
        run('wtype', '-s', '300', '-k', key)


class App:
    def __init__(self, kind):
        self.said = Path(f'/tmp/{kind}')
        output = self.said.open('w')
        self.process = subprocess.Popen(['/overlay', kind], stdin=subprocess.PIPE, stdout=output, stderr=output, text=True)

    def tell(self, line):
        print(line, file=self.process.stdin, flush=True)

    def count(self, line):
        return self.said.read_text().splitlines().count(line)


def until(what, there, within=10):
    end = time.monotonic() + within
    while not there():
        if time.monotonic() > end:
            print(f'FAIL {kind}: {what}')
            if kind == 'x11':
                print(run('xwininfo', '-root', '-tree'), run('xdotool', 'getwindowfocus'), run('xprop', '-root', '_NET_ACTIVE_WINDOW'))
            for said in ('game', 'over', 'sway.log'):
                if Path(f'/tmp/{said}').exists():
                    print(f'--- {said}\n{Path(f"/tmp/{said}").read_text()[-1500:]}')
            sys.exit(1)
        time.sleep(.1)
    print(f'  ok   {kind}: {what}', flush=True)


def colour(at):
    to = f'/pictures/overlay-{kind}.png'
    desktop.picture(to)
    data = subprocess.run(['convert', to, '-crop', f'1x1+{at[0]}+{at[1]}', '-depth', '8', 'rgb:-'], capture_output=True).stdout
    return tuple(data[:3])


def near(at, wanted):
    ours = colour(at)
    return len(ours) == 3 and all(abs(one - other) <= 3 for one, other in zip(ours, wanted))


def goes_to(who, what):
    """A click or key, done again until it's come: a window can take a moment to be ready."""
    def there():
        do()
        time.sleep(.2)
        return who.count(what) > before
    before = who.count(what)
    do = (lambda: desktop.click(*CLICK)) if what.endswith('click') else (lambda: desktop.key(what.split()[1]))
    until(f'"{what}"', there)


def inside():
    desktop.start()
    over = App('over')
    until("the app's own window", lambda: colour((WIDTH // 2, HEIGHT // 2)) == (192, 192, 192))
    game = App('game')
    until('a game over it', lambda: near((500, 350), GAME) and near((5, 5), GAME))
    until('hears of its shortcut', lambda: over.count('missing []') + (kind == 'wayland'))
    over.tell('lock')
    until('the overlay over the game, see-through', lambda: near(SOLID, HALF) and near(EMPTY, GAME))
    goes_to(game, 'game click')
    goes_to(game, 'game a')
    time.sleep(1)
    until("it's still there after a click on the game", lambda: near(SOLID, HALF))
    over.tell('size 160')
    until('higher, from the same corner', lambda: near((850, 535), HALF) and near(SOLID, GAME))
    over.tell('size 80')
    until('and as it was', lambda: near(SOLID, HALF) and near((850, 535), GAME))
    # Sway has nothing for shortcuts.
    desktop.key('ctrl+shift+o') if kind == 'x11' else over.tell('unlock')
    until('unlocked, it covers the screen', lambda: near((500, 350), (16, 48, 96)) and near((10, 10), (0, 255, 0)))
    clicks = game.count('game click'), game.count('game b')
    goes_to(over, 'unlocked click')
    goes_to(over, 'unlocked b')
    if clicks != (game.count('game click'), game.count('game b')):
        sys.exit(f'FAIL {kind}: the game got some too')
    over.tell('lock')
    until('locked again', lambda: near((500, 350), GAME) and near(SOLID, HALF))
    goes_to(game, 'game c')
    goes_to(game, 'game click')
    over.tell('close')
    until('gone', lambda: near(SOLID, GAME))
    if over.count('locked click') or over.count('app click'):
        sys.exit(f'FAIL {kind}: a click that was for the game came to us')
    print(f'{kind}: all fine.')


kind = os.environ.get(INSIDE)
if kind:
    desktop = X11() if kind == 'x11' else Wayland()
    inside()
elif len(sys.argv) == 2:
    outside(sys.argv[1])
else:
    sys.exit(__doc__)
