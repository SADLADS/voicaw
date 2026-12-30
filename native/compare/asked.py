#!/usr/bin/env python3
"""Sharing what a real Wayland desktop asks for itself (Sway's portal, PipeWire), which says yes by itself here:
  docker build -t voicaw-native-desktop native/compare/desktop
  cargo build -p voicaw-screen --example share
  compare/asked.py <folder for the picture>"""
import os, subprocess, sys, time
from pathlib import Path

INSIDE = 'VOICAW_INSIDE'
WIDTH, HEIGHT = 1000, 700
FIRST, SECOND = (200, 60, 30), (32, 96, 192)


def outside(folder):
    native = Path(__file__).resolve().parent.parent
    folder = Path(folder).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    example = (native / 'target/debug/examples/share').resolve()
    if not example.is_file():
        sys.exit(f'Not built: {example}')
    # Sway's portal only takes pictures from a graphics card's memory.
    card = next(Path('/dev/dri').glob('renderD*'), None)
    if not card:
        sys.exit('No graphics card')
    sys.exit(subprocess.run([
        'docker', 'run', '--device', str(card), '--group-add', str(card.stat().st_gid), '--rm', '--init', '--network', 'none', '--memory', '1g', '-u', 'someone', '-e', f'{INSIDE}=1',
        '-v', f'{Path(__file__).resolve()}:/check.py:ro', '-v', f'{example}:/share:ro', '-v', f'{folder}:/pictures',
        'voicaw-native-desktop', 'dbus-run-session', 'python3', '/check.py']).returncode)


def start(name, *command):
    log = open(f'/tmp/{name}.log', 'w')
    return subprocess.Popen(command, stdout=log, stderr=log)


def until(what, there, within=15):
    end = time.monotonic() + within
    while not there():
        if time.monotonic() > end:
            print(f'FAIL {what}')
            for log in sorted(Path('/tmp').glob('*.log')):
                print(f'--- {log}\n{log.read_text()[-1500:]}')
            sys.exit(1)
        time.sleep(.1)
    print(f'  ok   {what}', flush=True)


def picture(path):
    data = Path(path).read_bytes()
    head, pixels = data.split(b'\n', 1)
    _, width, height, _ = head.split()
    return int(width), int(height), pixels


def inside():
    os.environ.update(XDG_RUNTIME_DIR='/tmp', WLR_BACKENDS='headless', WLR_RENDERER='gles2', WLR_LIBINPUT_NO_DEVICES='1',
                      XDG_CURRENT_DESKTOP='sway', XDG_SESSION_TYPE='wayland')
    os.environ.pop('DISPLAY', None)
    config = Path.home() / '.config/xdg-desktop-portal-wlr/config'
    config.parent.mkdir(parents=True)
    config.write_text('[screencast]\nchooser_type=none\noutput_name=HEADLESS-1\n')
    hexed = lambda colour: '#%02x%02x%02x' % colour
    Path('/tmp/sway').write_text(f'output HEADLESS-1 resolution {WIDTH}x{HEIGHT}\noutput * bg {hexed(FIRST)} solid_color\n')
    start('sway', 'sway', '-c', '/tmp/sway')
    there = lambda pattern: next((str(it) for it in Path('/tmp').glob(pattern)), None)
    until('Sway', lambda: there('sway-ipc.*.sock') and there('wayland-?'))
    os.environ.update(SWAYSOCK=there('sway-ipc.*.sock'), WAYLAND_DISPLAY=Path(there('wayland-?')).name)
    start('pipewire', 'pipewire')
    until('PipeWire', lambda: there('pipewire-0'))
    start('wireplumber', 'wireplumber')
    time.sleep(1)
    backend = start('portal-wlr', '/usr/libexec/xdg-desktop-portal-wlr', '-l', 'DEBUG')
    time.sleep(.5)
    start('portal', '/usr/libexec/xdg-desktop-portal', '-v')
    time.sleep(.5)

    background = lambda colour: subprocess.run(['swaymsg', 'output', '*', 'bg', hexed(colour), 'solid_color'], capture_output=True)
    # What does it's gone; then the screen, as when it's unplugged.
    ways = {'its portal stops': backend.terminate, 'its screen goes': lambda: subprocess.run(['swaymsg', 'output', 'HEADLESS-1', 'unplug'])}
    for way, end in ways.items():
        if backend.poll() is not None:
            backend = start('portal-wlr', '/usr/libexec/xdg-desktop-portal-wlr', '-l', 'DEBUG')
            background(FIRST)
            time.sleep(1)
        said = Path('/tmp/share.log')
        share = start('share', '/share', '/tmp/picture.ppm', '350', '30', '--asked')
        until('it asks, and pictures may come', lambda: 'sharing' in said.read_text().splitlines())
        time.sleep(1)
        background(SECOND)
        time.sleep(2)
        end()
        until(f'it ends when {way}', lambda: share.poll() is not None)
        print('      ' + said.read_text().strip().replace('\n', '\n      '))
        width, height, pixels = picture('/tmp/picture.ppm')
        at = height // 2 * width * 3 + width // 2 * 3
        seen = tuple(pixels[at:at + 3])
        until(f'as large as asked: {width} by {height}', lambda: (width, height) == (500, 350), 0)
        until(f'as it was last: {seen}', lambda: all(abs(one - it) <= 4 for one, it in zip(seen, SECOND)), 0)
        time.sleep(.5)
    Path('/pictures/asked.ppm').write_bytes(Path('/tmp/picture.ppm').read_bytes())


if os.environ.get(INSIDE):
    inside()
else:
    outside(sys.argv[1])
