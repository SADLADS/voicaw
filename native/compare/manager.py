#!/usr/bin/env python3
"""As much of a window manager as full screen needs, for the X display in DISPLAY: a window that asks for it gets all of
the screen, and what it had before once it asks again. Says "ready", then "full" and "back"."""
import ctypes

x = ctypes.CDLL("libX11.so.6")
x.XOpenDisplay.restype = ctypes.c_void_p
x.XInternAtom.restype = x.XDefaultRootWindow.restype = ctypes.c_ulong
display = ctypes.c_void_p(x.XOpenDisplay(None))
root = ctypes.c_ulong(x.XDefaultRootWindow(display))
SUBSTRUCTURE_NOTIFY, CLIENT_MESSAGE, ATOM = 1 << 19, 33, 4


class Message(ctypes.Structure):
    _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("sent", ctypes.c_int), ("display", ctypes.c_void_p),
                ("window", ctypes.c_ulong), ("kind", ctypes.c_ulong), ("format", ctypes.c_int), ("data", ctypes.c_long * 5)]


class Event(ctypes.Union):
    _fields_ = [("message", Message), ("room", ctypes.c_long * 24)]


def atom(name):
    return x.XInternAtom(display, name, 0)


STATE, FULL = atom(b"_NET_WM_STATE"), atom(b"_NET_WM_STATE_FULLSCREEN")
before = {}


def geometry(window):
    top, (left, up, wide, high, edge, deep) = ctypes.c_ulong(), (ctypes.c_int() for _ in range(6))
    x.XGetGeometry(display, window, *map(ctypes.byref, (top, left, up, wide, high, edge, deep)))
    return left.value, up.value, wide.value, high.value


x.XSelectInput(display, root, ctypes.c_long(SUBSTRUCTURE_NOTIFY))
x.XSync(display, 0)
print("ready", flush=True)
event = Event()
while True:
    x.XNextEvent(display, ctypes.byref(event))
    message = event.message
    if message.type != CLIENT_MESSAGE or message.kind != STATE or FULL not in message.data[1:3]:
        continue
    window = ctypes.c_ulong(message.window)
    is_full = window.value in before
    # Off, on, or the other one.
    if message.data[0] == int(is_full):
        continue
    if is_full:
        place, states = before.pop(window.value), []
    else:
        before[window.value] = geometry(window)
        place, states = (0, 0, *geometry(root)[2:]), [FULL]
    x.XChangeProperty(display, window, ctypes.c_ulong(STATE), ctypes.c_ulong(ATOM), 32, 0, (ctypes.c_ulong * 1)(*states), len(states))
    x.XMoveResizeWindow(display, window, *place)
    x.XSync(display, 0)
    print("full" if states else "back", flush=True)
