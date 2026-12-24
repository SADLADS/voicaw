#!/usr/bin/env python3
"""The microphone and speakers for real (sound/examples/room.rs), in a pretend room where the microphone hears
the speakers: once on PulseAudio, once on PipeWire, both private ones that leave the computer's own sound alone.
First: cargo build --release -p voicaw-sound --example room, and node vectors/sound.mjs. Needs numpy.
compare/sound.py [pulse|pipewire]
compare/sound.py wine: what's for Windows, under Wine (in Docker, electronuserland/builder:wine) on such a PulseAudio.
First: check-windows.sh build --release -p voicaw-sound --example room"""
import os, re, signal, subprocess, sys, tempfile, time
from pathlib import Path
import numpy as np

HERE = Path(__file__).resolve().parent.parent
ROOM = HERE / 'target/release/examples/room'
WINDOWS_ROOM = HERE / 'target/windows/x86_64-pc-windows-gnu/release/examples/room.exe'
WINE = 'voicaw-wine-sound'
RATE = 48000
failed = []


def check(what, good, saw=''):
    print(f"  {'ok  ' if good else 'FAIL'} {what}{f' ({saw})' if saw != '' else ''}", flush=True)
    if not good:
        failed.append(what)


class Server:
    def __init__(self, kind, folder):
        self.kind, self.folder = kind, Path(folder)
        self.env = {**os.environ, 'XDG_RUNTIME_DIR': folder, 'HOME': folder, 'XDG_CONFIG_HOME': f'{folder}/config',
                    # The computer's own sound cards can't be reached even if everything else goes wrong.
                    'ALSA_CONFIG_PATH': '/dev/null'}
        for name in ('PULSE_SERVER', 'PULSE_RUNTIME_PATH', 'PULSE_COOKIE', 'DBUS_SESSION_BUS_ADDRESS'):
            self.env.pop(name, None)
        self.running = []
        self.command = [ROOM]
        if kind != 'pipewire':
            (self.folder / 'pulse').mkdir(mode=0o700)
            self.start('pulseaudio', '-n', '--daemonize=no', '--exit-idle-time=-1', '--use-pid-file=no',
                       '-L', f'module-native-protocol-unix auth-anonymous=1 socket={folder}/pulse/native')
        else:
            config = self.folder / 'config/wireplumber/wireplumber.conf.d'
            config.mkdir(parents=True)
            (config / 'no-hardware.conf').write_text('wireplumber.profiles = { main = { hardware.audio = disabled, '
                                                     'hardware.bluetooth = disabled, hardware.video-capture = disabled } }\n')
            # Without the priority a desktop's has, it can't keep up the short cycles it would choose.
            longer = self.folder / 'config/pipewire/pipewire.conf.d'
            longer.mkdir(parents=True)
            (longer / 'cycle.conf').write_text('context.properties = { default.clock.min-quantum = 1024 }\n')
            for program in ('pipewire', 'wireplumber', 'pipewire-pulse'):
                self.start(program)
                time.sleep(.7)
        for _ in range(50):
            if self.pactl('info', quiet=True):
                break
            time.sleep(.1)
        self.pactl('load-module', 'module-null-sink', 'sink_name=speakers', 'rate=48000', 'sink_properties=device.description=Desk')
        self.microphone = self.add_microphone('mic', 'Webcam')
        self.pactl('set-default-sink', 'speakers')
        self.pactl('set-default-source', 'mic')
        time.sleep(1)
        if kind == 'wine':
            self.pactl('load-module', 'module-null-sink', 'sink_name=elsewhere', 'sink_properties=device.description=Elsewhere')
            subprocess.run(['docker', 'run', '-d', '--rm', '--init', '--name', WINE, '--network', 'none', '--memory', '1g',
                            '-u', f'{os.getuid()}:{os.getgid()}', '-v', f'{folder}:{folder}', '-v', f'{WINDOWS_ROOM}:/room.exe:ro',
                            '-e', f'HOME={folder}', '-e', f'WINEPREFIX={folder}/wine', '-e', 'WINEDEBUG=-all',
                            '-e', f'PULSE_SERVER=unix:{folder}/pulse/native', '-w', '/', '--entrypoint', 'sleep',
                            'electronuserland/builder:wine', '600'], check=True, stdout=subprocess.DEVNULL)
            self.command = ['docker', 'exec', WINE, 'wine', '/room.exe']
            subprocess.run(['docker', 'exec', WINE, 'wineboot', '-i'], check=True, capture_output=True)

    def add_microphone(self, name, called):
        """One that hears the speakers, 30 ms later on PulseAudio."""
        called = f'device.description={called}'
        if self.kind == 'pipewire':
            # Its loopback's delay wanders: a direct link doesn't.
            module = self.pactl('load-module', 'module-null-sink', 'media.class=Audio/Source/Virtual', f'sink_name={name}',
                                'rate=48000', 'channel_map=mono', f'sink_properties={called}').strip()
            time.sleep(.5)
            subprocess.run(['pw-link', 'speakers:monitor_FL', f'{name}:input_MONO'], env=self.env, check=True)
            return module
        if 'room' not in self.pactl('list', 'short', 'sinks'):
            self.pactl('load-module', 'module-null-sink', 'sink_name=room', 'rate=48000', 'channels=1')
            self.pactl('load-module', 'module-loopback', 'source=speakers.monitor', 'sink=room', 'latency_msec=30',
                       'source_dont_move=true', 'sink_dont_move=true')
        return self.pactl('load-module', 'module-remap-source', 'master=room.monitor', f'source_name={name}',
                          f'source_properties={called}').strip()

    def start(self, *command):
        self.running.append(subprocess.Popen(command, env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))

    def stop(self):
        if self.kind == 'wine':
            subprocess.run(['docker', 'kill', WINE], capture_output=True)
        for process in reversed(self.running):
            process.send_signal(signal.SIGTERM)
        for process in self.running:
            process.wait(10)

    def pactl(self, *arguments, quiet=False):
        done = subprocess.run(['pactl', *arguments], env=self.env, capture_output=True, text=True)
        if done.returncode and not quiet:
            raise RuntimeError(f'pactl {arguments}: {done.stderr}')
        return done.stdout

    def room(self, **options):
        return subprocess.Popen([*self.command, *(f'{name}={value}' for name, value in options.items())], env=self.env,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)

    def sent(self, sound, seconds, **options):
        """What a call would send while `sound` is played."""
        plays, sent = self.folder / 'plays.f32', self.folder / 'sent.f32'
        sound.astype('<f4').tofile(plays)
        said = self.room(play=plays, sent=sent, seconds=seconds, **options).communicate(timeout=seconds + 15)[0]
        return np.fromfile(sent, '<f4'), said


def db(sound):
    return 10 * np.log10(np.mean(sound.astype(float) ** 2) + 1e-12)


def gaps(sound, hertz):
    """How often a steady tone jumps: each 10 ms should go on where the last left off."""
    if db(sound) < -40:
        return 'silence'
    frames = sound[:len(sound) // 480 * 480].reshape(-1, 480) @ np.exp(-2j * np.pi * hertz * np.arange(480) / RATE)
    turn = np.angle(frames[1:] * np.conj(frames[:-1]) * np.exp(-2j * np.pi * hertz * 480 / RATE))
    return int(np.sum(np.abs(turn) > .1))


def run(kind):
    print(kind)
    with tempfile.TemporaryDirectory(prefix='voicaw-sound-') as folder:
        server = Server(kind, folder)
        try:
            tests(server)
        finally:
            server.stop()


def tests(server):
    devices = subprocess.run([*server.command, 'devices'], env=server.env, capture_output=True, text=True).stdout
    names = re.findall(r'name: "(.*?)"', devices)
    microphones = devices[:devices.index('speakers: [')]
    # Wine's own list: with what the speakers play, and defaults of its own.
    wine = server.kind == 'wine'
    check('lists the devices by name', 'Webcam' in microphones and 'Desk' in names and ('onitor' not in devices or wine), names)
    check('knows the default ones', 'default_microphone: Some' in devices if wine else re.search(r'default_microphone: Some\(\s*"Webcam"', devices) and
          re.search(r'default_speakers: Some\(\s*"Desk"', devices))

    voice = np.tile(np.fromfile(HERE / 'vectors/data/sound-in.s16', '<i2')[:RATE] / 32767, 8)
    echo, _ = server.sent(voice, 6, echo='off')
    cancelled, said = server.sent(voice, 6)
    by = db(echo[3 * RATE:]) - db(cancelled[3 * RATE:])
    check('hears the speakers, and cancels it', db(echo[3 * RATE:]) > -40 and by > 15, f'{by:.0f} dB quieter')
    check('hears nothing once off', '0 after it was off' in said, re.search('frames.*', said)[0])
    check('hears everything', abs(len(cancelled) / RATE - 6) < .2, f'{len(cancelled) / RATE:.2f} s of 6')

    clicks = np.zeros(8 * RATE)
    clicks[RATE // 2::RATE // 2] = .9
    heard, said = server.sent(clicks, 6, echo='off')
    at = np.flatnonzero(np.abs(heard) > .1)
    at = at[np.insert(np.diff(at) > 4800, 0, True)] if len(at) else at
    at = at[2:]  # The room's cable adjusts itself at first.
    check('keeps time', len(at) >= 8 and np.ptp(np.diff(at)) <= 256, f'{len(at)} clicks, within {np.ptp(np.diff(at)) if len(at) > 1 else "?"} samples')

    if len(at):
        # Where the recording was when the first frame came, against which click that was.
        played = int(re.search(r'played (\d+)', said)[1]) - 480
        late = (played + at[0]) % (RATE // 2)
        print(f'       {1000 * late / RATE:.0f} ms from given to the speakers to heard, {'all ours' if server.kind == 'pipewire' else "30 of them the room's"}')

    tone = .3 * np.sin(2 * np.pi * 440 * np.arange(12 * RATE) / RATE)
    heard, _ = server.sent(tone, 5, echo='off')
    jumps = gaps(heard[RATE:], 440)
    check('no gaps', jumps == 0, jumps)
    busy = [subprocess.Popen([sys.executable, '-c', 'while True: pass']) for _ in range(os.cpu_count())]
    try:
        heard, _ = server.sent(tone, 5, echo='off')
    finally:
        for process in busy:
            process.kill()
            process.wait()
    print(f'       with every processor busy: {gaps(heard[RATE:], 440)} gaps in 4 s')

    if wine:
        chosen = {which: re.search(rf'id: "([^"]*)",\s*name: "{which}"', devices)[1] for which in ('Webcam', 'Elsewhere')}
        heard, _ = server.sent(tone, 2, echo='off', mic=chosen['Webcam'])
        check('hears the chosen microphone', db(heard[RATE:]) > -40)
        heard, _ = server.sent(tone, 2, echo='off', speakers=chosen['Elsewhere'])
        check('plays on the chosen speakers, not the others', db(heard[RATE:]) < -60, f'{db(heard[RATE:]):.0f} dB')
        return

    for noise in ('off', 'standard', 'strong'):
        plays = server.folder / 'plays.f32'
        process = server.room(play=plays, sent=server.folder / 'sent.f32', seconds=5, noise=noise)
        time.sleep(1.5)
        used = lambda: sum(map(int, Path(f'/proc/{process.pid}/stat').read_text().split()[13:15])) / os.sysconf('SC_CLK_TCK')
        before = used()
        time.sleep(3)
        print(f'       noise suppression {noise}: {100 * (used() - before) / 3:.1f}% of a processor')
        process.communicate()

    plays, sent = server.folder / 'plays.f32', server.folder / 'long.f32'
    process = server.room(play=plays, sent=sent, seconds=14, mic='mic', speakers='speakers')
    time.sleep(1.5)
    outputs = server.pactl('list', 'sink-inputs') + server.pactl('list', 'source-outputs')
    check('is called Voicaw in the volume control', outputs.count('application.name = "Voicaw"') == 2)
    headset = server.add_microphone('headset', 'Headset')
    server.pactl('unload-module', server.microphone)
    time.sleep(2)
    before = sent.stat().st_size
    time.sleep(1)
    # PipeWire can offer what the speakers play before the other microphone: then it's ended, to be opened again.
    check('goes on with another microphone', sent.stat().st_size > before or server.kind == 'pipewire')
    again, said = server.sent(tone, 2, mic='mic', echo='off')
    check('finds the other one when opened again', 'lost' not in said and db(again) > -40, f'{db(again):.0f} dB')
    server.pactl('unload-module', headset)
    # At once on PulseAudio; PipeWire just leaves it without sound, which is noticed after 5 s.
    check('says when there is none left (not the speakers instead)', 'lost' in process.communicate(timeout=30)[0])
    process = server.room(play=plays, sent=sent, seconds=3)
    said = process.communicate(timeout=30)[0]
    check('and when there was none to begin with', 'no device' in said, said.strip())
    server.add_microphone('mic', 'Webcam')
    process = server.room(play=plays, sent=sent, seconds=4)
    time.sleep(1.5)
    server.stop()
    check('says when the sound server is gone', 'lost' in process.communicate(timeout=30)[0])


if __name__ == '__main__':
    for kind in sys.argv[1:] or ['pulse', 'pipewire']:
        run(kind)
    if failed:
        sys.exit(f'{len(failed)} failed')
    print('All fine.')
