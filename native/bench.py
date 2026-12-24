#!/usr/bin/env python3
"""Measures the native app under Xvfb (../NATIVE.md, Speed and tidiness).

  source env.sh && cargo build --release && cargo build --release --features drive --example box && ./bench.py            print the numbers
  ./bench.py --save "A1: an empty window"                         also add them to BENCH.md

The server has no graphics card, so numbers only compare with earlier ones from here. Each start
is repeated and the middle one taken. BENCH_DISPLAY: default :86."""
import json, os, subprocess, sys, tempfile, time
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
APP = HERE / "target/release/voicaw"
BOX = HERE / "target/release/examples/box"
DISPLAY = os.environ.get("BENCH_DISPLAY", ":86")
STARTS = 7
# The longest there is, all in one line, some of it misspelled.
LONG = ("The quick brown fox jumps ovre the lazy dog, then goes home. " * 70)[:3900]


def start(env):
    """The app, and ms from launching it to its first frame."""
    began = time.monotonic()
    app = subprocess.Popen([APP], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    for line in app.stdout:
        if line.strip() == "bench first-frame":
            return app, (time.monotonic() - began) * 1000
    raise SystemExit(f"the app ended ({app.wait()}) before drawing anything")


def memory_mb(pid):
    lines = Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()
    return next(int(l.split()[1]) for l in lines if l.startswith("Pss:")) / 1024


def cpu_seconds(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().rpartition(") ")[2].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def stop(app):
    app.terminate()
    app.wait(timeout=10)


def typing(env, text):
    """ms from pressing a key to seeing it, at the end of `text` in the message box, each of 60 times."""
    with tempfile.NamedTemporaryFile("w", suffix=".json") as texts:
        json.dump([text], texts)
        texts.flush()
        box = subprocess.Popen([BOX, texts.name], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        keys = subprocess.Popen([sys.executable, HERE / "compare/xinput.py"], env=env, text=True,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE)

        def ask(command):
            print(command, file=keys.stdin, flush=True)
            answer = keys.stdout.readline().strip()
            if not answer.startswith("ok"):
                raise SystemExit(f"{command}: {answer}")
            return answer[3:]

        try:
            time.sleep(2)
            ask("size 629 300")
            for key in ("F5", "ctrl+End"):
                ask(f"key {key}")
            time.sleep(1)
            return json.loads(ask("time 20 20 589 200 60"))
        finally:
            keys.stdin.close()
            keys.wait()
            stop(box)


def measure(env):
    starts = []
    for _ in range(STARTS):
        app, ms = start(env)
        starts.append(ms)
        stop(app)
    app, _ = start(env)
    time.sleep(5)
    before = cpu_seconds(app.pid)
    time.sleep(10)
    idle = (cpu_seconds(app.pid) - before) / 10 * 100
    memory = memory_mb(app.pid)
    stop(app)
    short, long = sorted(typing(env, "Hello ")), sorted(typing(env, LONG))
    return {
        "first frame (ms)": round(median(starts)),
        "memory at rest (MB)": round(memory),
        "processor when idle (%)": round(idle, 1),
        "a key to it showing (ms)": f"{median(short):.0f}, slowest {short[-1]:.0f}",
        "the same, 3,900 letters in (ms)": f"{median(long):.0f}, slowest {long[-1]:.0f}",
        "program (MB)": round(APP.stat().st_size / 1e6, 1),
    }


def save(label, results):
    book = HERE / "BENCH.md"
    commit = subprocess.check_output(["git", "rev-parse", "--short", "HEAD"], cwd=HERE, text=True).strip()
    if not book.exists():
        book.write_text("# Measurements\n\nMade by `bench.py` on the server (no graphics card), newest last. "
                        "The commit is the one before the change measured.\n")
    with book.open("a") as f:
        f.write(f"\n## {time.strftime('%Y-%m-%d')} · {label} (after {commit})\n\n")
        f.writelines(f"- {name}: {value}\n" for name, value in results.items())


def main():
    screen = subprocess.Popen(["Xvfb", DISPLAY, "-screen", "0", "1600x1000x24"], stderr=subprocess.DEVNULL)
    try:
        time.sleep(1)
        if screen.poll() is not None:
            raise SystemExit(f"Xvfb couldn't start on {DISPLAY}: is it in use?")
        env = {**os.environ, "DISPLAY": DISPLAY, "WAYLAND_DISPLAY": "", "VOICAW_BENCH": "1"}
        results = measure(env)
    finally:
        screen.terminate()
        screen.wait()
    for name, value in results.items():
        print(f"{name}: {value}")
    if sys.argv[1:2] == ["--save"]:
        save(sys.argv[2], results)


main()
