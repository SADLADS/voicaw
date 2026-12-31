#!/usr/bin/env python3
"""A real mouse and keyboard for the X display in DISPLAY (XTEST), for drive.mjs. Reads one command
a line and answers "ok", with what it asks for, or "error ...":

  size W H          the app's window at the top left corner, this big, with the keyboard
  move X Y | click X Y [BUTTON [ctrl|shift|alt]] | double X Y | triple X Y | wheel X Y NOTCHES [ctrl|shift|alt] (down is positive)
  time X Y W H N    the ms from pressing a letter to that part of the screen changing, N times
  front [TITLE]     the app's window over the others, or that one
  close [TITLE]     asks the app's window to close, or that one
  down NAME | up NAME  that key, until it's let go
  hidden 1|0        fails unless the pointer is, or isn't
  drag X1 Y1 X2 Y2 [MS it stays there [a held key]] | type "JSON TEXT" | key [ctrl+][shift+][alt+]NAME (X's names: Return, Left, a)"""
import ctypes
import json
import subprocess
import sys
import time

x = ctypes.CDLL("libX11.so.6")
xtst = ctypes.CDLL("libXtst.so.6")
x.XOpenDisplay.restype = ctypes.c_void_p
x.XStringToKeysym.restype = x.XkbKeycodeToKeysym.restype = ctypes.c_ulong
display = ctypes.c_void_p(x.XOpenDisplay(None))
STEP = 0.02
MODIFIERS = {"ctrl": 0xFFE3, "shift": 0xFFE1, "alt": 0xFFE9}


def press(code, down):
    xtst.XTestFakeKeyEvent(display, code, int(down), 0)
    x.XFlush(display)


def code_of(keysym):
    return x.XKeysymToKeycode(display, ctypes.c_ulong(keysym))


def with_held(held, code):
    codes = [code_of(MODIFIERS[name]) for name in held]
    for c in codes:
        press(c, True)
    press(code, True)
    press(code, False)
    for c in reversed(codes):
        press(c, False)
    x.XSync(display, 0)
    time.sleep(STEP)


def key(name):
    *held, last = name.split("+")
    keysym = x.XStringToKeysym(last.encode())
    if not keysym or not code_of(keysym):
        raise ValueError(f"no key called {last}")
    with_held(held, code_of(keysym))


def hold(name, down):
    press(code_of(x.XStringToKeysym(name.encode())), down)


def type_text(text):
    for c in text:
        keysym = {"\n": 0xFF0D, "\t": 0xFF09}.get(c, ord(c))
        if "\u0e00" < c < "\u0e60":  # Thai, on a Thai keyboard (setxkbmap th).
            keysym = ord(c) - 0xE00 + 0xDA0
        code = code_of(keysym) if keysym < 0x100 or 0xDA0 < keysym < 0xE00 or keysym >= 0xFF00 else 0
        if not code:
            raise ValueError(f"no key types {c!r}")
        with_held([] if x.XkbKeycodeToKeysym(display, code, 0, 0) == keysym else ["shift"], code)


def move(a, b):
    xtst.XTestFakeMotionEvent(display, -1, round(float(a)), round(float(b)), 0)
    x.XSync(display, 0)
    time.sleep(STEP)


def button(number, down):
    xtst.XTestFakeButtonEvent(display, int(number), int(down), 0)
    x.XSync(display, 0)


def click(a, b, number=1, held=None, times=1):
    move(a, b)
    if held:
        press(code_of(MODIFIERS[held]), True)
    for _ in range(times):
        button(number, True)
        button(number, False)
        time.sleep(STEP)
    if held:
        press(code_of(MODIFIERS[held]), False)


def drag(a, b, c, d, held=0, key=None):
    move(a, b)
    button(1, True)
    if key:
        press(code_of(MODIFIERS[key]), True)
    for i in range(1, 11):
        move(float(a) + (float(c) - float(a)) * i / 10, float(b) + (float(d) - float(b)) * i / 10)
    time.sleep(float(held) / 1000)
    button(1, False)
    if key:
        press(code_of(MODIFIERS[key]), False)


def wheel(a, b, notches, held=None):
    move(a, b)
    for _ in range(abs(int(notches))):
        click(a, b, 5 if int(notches) > 0 else 4, held)


def find(title):
    """The app's window, by what it's called now: it's the same one from then on."""
    global window
    tree = subprocess.run(["xwininfo", "-root", "-children"], capture_output=True, text=True, check=True).stdout
    windows = [line.split()[0] for line in tree.splitlines() if f'"{title}"' in line]
    if len(windows) != 1:
        raise ValueError(f"{len(windows)} windows called {title}")
    window = ctypes.c_ulong(int(windows[0], 16))


def front(*title):
    """That window over the others, with the keyboard: the app's own without a title. As a window manager would."""
    global window
    own = window
    try:
        if title:
            find(" ".join(title))
        x.XRaiseWindow(display, window)
        x.XSetInputFocus(display, window, 1, 0)
        x.XSync(display, 0)
    finally:
        window = own


class Message(ctypes.Structure):
    """XClientMessageEvent, with the room every event has."""
    _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("sent", ctypes.c_int), ("display", ctypes.c_void_p),
                ("window", ctypes.c_ulong), ("kind", ctypes.c_ulong), ("format", ctypes.c_int), ("data", ctypes.c_long * 5),
                ("room", ctypes.c_long * 12)]


def close(*title):
    """Asks that window to close, as the button of a window manager does."""
    global window
    own = window
    try:
        if title:
            find(" ".join(title))
        x.XInternAtom.restype = ctypes.c_ulong
        protocols, gone = (x.XInternAtom(display, name, 0) for name in (b"WM_PROTOCOLS", b"WM_DELETE_WINDOW"))
        message = Message(type=33, window=window.value, kind=protocols, format=32, data=(gone, 0))
        x.XSendEvent(display, window, 0, ctypes.c_long(0), ctypes.byref(message))
        x.XSync(display, 0)
    finally:
        window = own


def size(width, height):
    x.XMoveResizeWindow(display, window, 0, 0, int(width), int(height))
    # There's no window manager here to give it the keyboard.
    x.XSetInputFocus(display, window, 1, 0)
    x.XSync(display, 0)


class Pointer(ctypes.Structure):
    """XFixesCursorImage."""
    _fields_ = [("x", ctypes.c_short), ("y", ctypes.c_short), ("width", ctypes.c_ushort), ("height", ctypes.c_ushort),
                ("xhot", ctypes.c_ushort), ("yhot", ctypes.c_ushort), ("serial", ctypes.c_ulong),
                ("pixels", ctypes.POINTER(ctypes.c_ulong))]


def hidden(wanted):
    fixes = ctypes.CDLL("libXfixes.so.3")
    fixes.XFixesGetCursorImage.restype = ctypes.POINTER(Pointer)
    # It's the window that says so, a moment later.
    for _ in range(50):
        image = fixes.XFixesGetCursorImage(display).contents
        if any(image.pixels[at] for at in range(image.width * image.height)) != bool(int(wanted)):
            return
        time.sleep(STEP)
    raise ValueError("the pointer is " + ("seen" if int(wanted) else "hidden"))


class Image(ctypes.Structure):
    """The start of Xlib's XImage."""
    _fields_ = [("width", ctypes.c_int), ("height", ctypes.c_int), ("xoffset", ctypes.c_int),
                ("format", ctypes.c_int), ("data", ctypes.c_void_p)]


x.XGetImage.restype = ctypes.POINTER(Image)
x.XDefaultRootWindow.restype = ctypes.c_ulong


def look(a, b, width, height):
    root = ctypes.c_ulong(x.XDefaultRootWindow(display))
    image = x.XGetImage(display, root, a, b, width, height, ctypes.c_ulong(0xFFFFFFFF), 2)
    seen = ctypes.string_at(image.contents.data, width * height * 4)
    x.XDestroyImage(image)
    return seen


def time_typing(a, b, width, height, times):
    area = int(a), int(b), int(width), int(height)
    took = []
    for n in range(int(times)):
        # Not always the same moment between two of the screen's refreshes.
        time.sleep(0.1 + 0.0037 * (n % 5))
        before = look(*area)
        began = time.perf_counter()
        code = code_of(ord("etaoins"[n % 7]))
        press(code, True)
        press(code, False)
        while look(*area) == before:
            if time.perf_counter() - began > 2:
                raise ValueError("nothing changed")
        took.append(round((time.perf_counter() - began) * 1000, 1))
    return json.dumps(took)


COMMANDS = {"find": find, "front": front, "close": close, "hidden": hidden, "size": size, "time": time_typing, "move": move, "click": click, "wheel": wheel, "drag": drag,
            "down": lambda name: hold(name, True), "up": lambda name: hold(name, False),
            "grab": lambda a, b: (move(a, b), button(1, True)) and None, "drop": lambda: button(1, False),
            "double": lambda a, b: click(a, b, times=2), "triple": lambda a, b: click(a, b, times=3)}
for line in sys.stdin:
    name, _, rest = line.strip().partition(" ")
    said = None
    try:
        if name == "type":
            type_text(json.loads(rest))
        elif name == "key":
            key(rest)
        else:
            said = COMMANDS[name](*rest.split())
        print("ok" if said is None else f"ok {said}", flush=True)
    except Exception as error:
        print("error", error, flush=True)
