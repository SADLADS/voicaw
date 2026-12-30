#!/usr/bin/env python3
"""A window with files to drag out of it, as a file manager has (compare/tray.mjs): dropping.py X Y FILE..., where it's put.
Says "dragged" once they were dropped or not."""
import sys
from pathlib import Path
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gdk, Gtk  # noqa: E402

x, y, *files = sys.argv[1:]
window = Gtk.Window(type=Gtk.WindowType.POPUP)
window.set_default_size(100, 60)
box = Gtk.EventBox()
box.add(Gtk.Label(label='files'))
window.add(box)
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
box.drag_source_add_uri_targets()
box.connect('drag-data-get', lambda _w, _c, data, _i, _t: data.set_uris([Path(one).as_uri() for one in files]))
box.connect('drag-end', lambda *_: print('dragged', flush=True))
window.move(int(x), int(y))
window.show_all()
print('ready', flush=True)
Gtk.main()
