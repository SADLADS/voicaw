"""Whether DISPLAY's screen saver is on: how a screen that's to stay on is told from one that turns itself off."""
import ctypes


class Info(ctypes.Structure):
    _fields_ = [('window', ctypes.c_ulong), ('state', ctypes.c_int), ('kind', ctypes.c_int),
                ('since', ctypes.c_ulong), ('idle', ctypes.c_ulong), ('events', ctypes.c_ulong)]


x11, saver = ctypes.CDLL('libX11.so.6'), ctypes.CDLL('libXss.so.1')
x11.XOpenDisplay.restype = ctypes.c_void_p
display = ctypes.c_void_p(x11.XOpenDisplay(None))
info = Info()
assert saver.XScreenSaverQueryInfo(display, ctypes.c_ulong(x11.XDefaultRootWindow(display)), ctypes.byref(info))
print('on' if info.state == 1 else 'off')
