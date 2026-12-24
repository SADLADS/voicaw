#!/usr/bin/env python3
"""A video's sound and pictures together, for real: the window under Xvfb, and a private PulseAudio or PipeWire whose speakers
are recorded (sound.py's). A long version of the samples (decoder/tests/samples/make.sh) is made with ffmpeg: every
second the picture turns white and a tone starts.
  cargo build --release -p voicaw-decoder && cargo build --release -p voicaw-app --features drive --example video
  compare/video.py [pulse|pipewire]"""
import os, re, statistics, subprocess, sys, tempfile, threading, time
from pathlib import Path
import numpy as np
from sound import HERE, RATE, Server

VIDEO = HERE / 'target/release/examples/video'
DISPLAY = os.environ.get('DRIVE_DISPLAY', ':88')
SECONDS = 12


def make(path):
    tone = "if(lt(mod(t,1),0.2),0.5*sin(2*PI*1000*t),0)"
    subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 'lavfi', '-i', f'color=black:s=1280x720:r=50:d={SECONDS}',
                    '-f', 'lavfi', '-i', f"aevalsrc='{tone}|{tone}':s=48000:d={SECONDS}",
                    '-vf', "drawbox=c=white:t=fill:enable='lt(mod(t,1),0.2)'", '-c:v', 'libx264', '-c:a', 'aac', path], check=True)


def record(env, blocks, stop):
    """What the speakers play, with when each piece came."""
    process = subprocess.Popen(['parec', '-d', 'speakers.monitor', '--format=float32le', '--channels=1', f'--rate={RATE}',
                                '--latency-msec=5', '--raw'], env=env, stdout=subprocess.PIPE)
    while not stop.is_set():
        block = os.read(process.stdout.fileno(), 1 << 16)
        blocks.append((time.time(), np.frombuffer(block[:len(block) // 4 * 4], '<f4')))
    process.kill()
    process.wait()


def tones(blocks):
    """When each started. A piece came when its last was played."""
    began, quiet = [], 0
    for at, block in blocks:
        for place in np.nonzero(np.abs(block) > .1)[0]:
            when = at - (len(block) - place) / RATE
            if when - quiet > .3:
                began.append(when)
            quiet = when
    return began


with tempfile.TemporaryDirectory(prefix='voicaw-video-') as folder:
    server = Server((sys.argv[1:] or ['pulse'])[0], folder)
    screen = subprocess.Popen(['Xvfb', DISPLAY, '-noreset', '-screen', '0', '1100x950x24'], stderr=subprocess.DEVNULL)
    stop, blocks = threading.Event(), []
    try:
        make(f'{folder}/video.mp4')
        env = {**server.env, 'DISPLAY': DISPLAY, 'WAYLAND_DISPLAY': '', 'VOICAW_BENCH': '1'}
        listener = threading.Thread(target=record, args=(server.env, blocks, stop))
        listener.start()
        app = subprocess.Popen([VIDEO, f'{folder}/video.mp4'], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        keys = subprocess.Popen([sys.executable, HERE / 'compare/xinput.py'], env=env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        next(line for line in app.stdout if 'bench picture' in line)
        time.sleep(.3)
        print('key space', file=keys.stdin, flush=True)
        time.sleep(SECONDS + 1.5)
        app.terminate()
        shown = [(int(at), int(now) / 1000) for at, now in re.findall(r'bench picture (\d+) (\d+)', app.stdout.read())]
        keys.stdin.close()
        keys.wait()
        stop.set()
        listener.join()
    finally:
        stop.set()
        server.stop()
        screen.terminate()
        screen.wait()

# When the video began, by each picture and by each tone.
heard = tones(blocks)
pictures = statistics.median(now - at / 1000 for at, now in shown)
apart = [(pictures + second - sound) * 1000 for second, sound in enumerate(heard)]
gaps = [(b[1] - a[1]) * 1000 for a, b in zip(shown, shown[1:])]
print(f'{len(shown)} of {SECONDS * 50} pictures, {statistics.median(gaps):.0f} ms apart, at most {max(gaps):.0f}')
print(f'{len(heard)} tones; the picture came {statistics.median(apart):.0f} ms after its sound (from {min(apart):.0f} to {max(apart):.0f})')
if len(shown) < SECONDS * 50 * .97 or len(heard) < SECONDS - 1 or max(map(abs, apart[1:])) > 40:
    sys.exit('Not together.')
print('All fine.')
