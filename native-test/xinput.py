"""Real mouse and keyboard events for an X display (XTEST), so both apps get the same input.
python3 xinput.py wheel-up X Y SECONDS | click X Y | type TEXT   (DISPLAY says which screen)"""
import ctypes, sys, time
x = ctypes.CDLL("libX11.so.6"); t = ctypes.CDLL("libXtst.so.6")
x.XOpenDisplay.restype = ctypes.c_void_p
x.XStringToKeysym.restype = ctypes.c_ulong
d = ctypes.c_void_p(x.XOpenDisplay(None))
flush = lambda: x.XFlush(d)
def button(n):
    t.XTestFakeButtonEvent(d, n, 1, 0); t.XTestFakeButtonEvent(d, n, 0, 0); flush()
def key(name, shift=False):
    code = x.XKeysymToKeycode(d, ctypes.c_ulong(x.XStringToKeysym(name.encode())))
    sh = x.XKeysymToKeycode(d, ctypes.c_ulong(0xFFE1))
    if shift: t.XTestFakeKeyEvent(d, sh, 1, 0)
    t.XTestFakeKeyEvent(d, code, 1, 0); t.XTestFakeKeyEvent(d, code, 0, 0)
    if shift: t.XTestFakeKeyEvent(d, sh, 0, 0)
    flush(); time.sleep(0.03)
def move(a, b):
    t.XTestFakeMotionEvent(d, -1, int(a), int(b), 0); flush(); time.sleep(0.1)
cmd, *a = sys.argv[1:]
if cmd == "wheel-up":
    move(a[0], a[1]); end = time.time() + float(a[2])
    while time.time() < end: button(4); time.sleep(0.05)
elif cmd == "click":
    move(a[0], a[1]); button(1)
elif cmd == "type":
    for c in a[0]:
        if c == "\n": key("Return")
        else: key("space" if c == " " else c, c.isupper())
x.XSync(d, 0)
