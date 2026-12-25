#!/usr/bin/env python3
"""Measures the native app under Xvfb (../NATIVE.md, Speed and tidiness).

  source env.sh && cargo build --release && cargo build --release --features drive --example box --example pdf && ./bench.py            print the numbers
  ./bench.py --save "A1: an empty window"                         also add them to BENCH.md

The server has no graphics card, so numbers only compare with earlier ones from here. Each start
is repeated and the middle one taken. BENCH_DISPLAY: default :86."""
import json, os, subprocess, sys, tempfile, time
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
APP = HERE / "target/release/voicaw"
BOX = HERE / "target/release/examples/box"
PDF = HERE / "target/release/examples/pdf"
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


def from_tray(env):
    """MB while it's only in the tray, and ms from starting it again to the window it then opens."""
    app = subprocess.Popen([APP, "--hidden"], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    time.sleep(2)
    memory = memory_mb(app.pid)
    began = time.monotonic()
    subprocess.run([APP], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10, check=True)
    next(line for line in app.stdout if line.strip() == "bench first-frame")
    took = (time.monotonic() - began) * 1000
    stop(app)
    return memory, took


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
            ask("find Voicaw")
            ask("size 629 300")
            for key in ("F5", "ctrl+End"):
                ask(f"key {key}")
            time.sleep(1)
            return json.loads(ask("time 20 20 589 200 60"))
        finally:
            keys.stdin.close()
            keys.wait()
            stop(box)


def long_pdf(pages=300, lines=60):
    """A book: pages full of text in a font every PDF reader has."""
    text = lambda page: "\n".join(f"(Page {page}, line {line}: {LONG[line:line + 85]}) Tj T*" for line in range(lines))
    objects = ["<< /Type /Catalog /Pages 2 0 R >>",
               f"<< /Type /Pages /Count {pages} /Kids [{' '.join(f'{4 + 2 * page} 0 R' for page in range(pages))}] >>",
               "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>"]
    for page in range(pages):
        drawn = f"BT /F1 11 Tf 12 TL 72 780 Td\n{text(page + 1)}\nET"
        objects += [f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {5 + 2 * page} 0 R "
                    "/Resources << /Font << /F1 3 0 R >> >> >>",
                    f"<< /Length {len(drawn)} >>\nstream\n{drawn}\nendstream"]
    out, places = "%PDF-1.7\n", []
    for number, content in enumerate(objects, 1):
        places.append(len(out))
        out += f"{number} 0 obj\n{content}\nendobj\n"
    table = "".join(f"{place:010} 00000 n \n" for place in places)
    size = len(objects) + 1
    return (f"{out}xref\n0 {size}\n0000000000 65535 f \n{table}trailer\n<< /Size {size} /Root 1 0 R >>\n"
            f"startxref\n{len(out)}\n%%EOF\n").encode()


def children(pid):
    return [int(child) for child in Path(f"/proc/{pid}/task/{pid}/children").read_text().split()]


def reading(env):
    """A long PDF: ms from starting to its first page being sharp, ms from a key to a page far
    away being sharp, and the memory after it all, with the process that draws."""
    with tempfile.NamedTemporaryFile(suffix=".pdf") as file:
        file.write(long_pdf())
        file.flush()
        began = time.monotonic()
        app = subprocess.Popen([PDF, file.name], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        keys = subprocess.Popen([sys.executable, HERE / "compare/xinput.py"], env=env, text=True,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE)

        def sharp():
            for line in app.stdout:
                if line.strip() == "bench pdf-sharp":
                    return time.monotonic()
            raise SystemExit("the PDF's window ended")

        def jump(key):
            began = time.monotonic()
            print(f"key {key}", file=keys.stdin, flush=True)
            took = (sharp() - began) * 1000
            keys.stdout.readline()
            time.sleep(0.3)
            return took

        try:
            opened = (sharp() - began) * 1000
            time.sleep(1)
            far = [jump(key) for _ in range(15) for key in ("End", "Home")]
            return opened, far, memory_mb(app.pid), sum(map(memory_mb, children(app.pid)))
        finally:
            keys.stdin.close()
            keys.wait()
            stop(app)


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
    tray_memory, tray_opened = from_tray(env)
    short, long = sorted(typing(env, "Hello ")), sorted(typing(env, LONG))
    opened, far, pdf_memory, drawing_memory = reading(env)
    return {
        "first frame (ms)": round(median(starts)),
        "memory at rest (MB)": round(memory),
        "memory in the tray (MB)": round(tray_memory),
        "opened from the tray (ms)": round(tray_opened),
        "processor when idle (%)": round(idle, 1),
        "a key to it showing (ms)": f"{median(short):.0f}, slowest {short[-1]:.0f}",
        "the same, 3,900 letters in (ms)": f"{median(long):.0f}, slowest {long[-1]:.0f}",
        "a 300-page PDF, from starting to its first page (ms)": round(opened),
        "to a page far away in it (ms)": f"{median(far):.0f}, slowest {max(far):.0f}",
        "memory with it open (MB)": f"{pdf_memory:.0f}, and {drawing_memory:.0f} for drawing",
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
        # Beside one that's in use, and not in its folder.
        with tempfile.TemporaryDirectory() as home:
            env = {**os.environ, "DISPLAY": DISPLAY, "WAYLAND_DISPLAY": "", "VOICAW_BENCH": "1", "XDG_DATA_HOME": home}
            results = measure(env)
    finally:
        screen.terminate()
        screen.wait()
    for name, value in results.items():
        print(f"{name}: {value}")
    if sys.argv[1:2] == ["--save"]:
        save(sys.argv[2], results)


main()
