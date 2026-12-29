#!/usr/bin/env python3
"""Stands in for the desktop's dialog that asks where to save something, on a bus of its own (compare/attachments.mjs):
each time it says what's suggested, then answers with the next line it's given: a path, or nothing for Cancel."""
import sys
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
from pathlib import Path

DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName('org.freedesktop.portal.Desktop', bus)


class Request(dbus.service.Object):
    @dbus.service.signal('org.freedesktop.portal.Request', signature='ua{sv}')
    def Response(self, answer, results):
        pass

    @dbus.service.method('org.freedesktop.portal.Request')
    def Close(self):
        pass


class Desktop(dbus.service.Object):
    @dbus.service.method('org.freedesktop.portal.FileChooser', in_signature='ssa{sv}', out_signature='o', sender_keyword='sender')
    def SaveFile(self, _window, _title, options, sender):
        path = f"/org/freedesktop/portal/desktop/request/{sender[1:].replace('.', '_')}/{options['handle_token']}"
        request = Request(bus, path)
        print(options['current_name'], flush=True)

        def answer():
            where = sys.stdin.readline().strip()
            uris = dbus.Array([Path(where).as_uri()] if where else [], signature='s')
            request.Response(dbus.UInt32(0 if where else 1), {'uris': uris})
        GLib.timeout_add(50, answer)
        return dbus.ObjectPath(path)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature='ss', out_signature='v')
    def Get(self, _interface, _name):
        return dbus.UInt32(4)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature='s', out_signature='a{sv}')
    def GetAll(self, _interface):
        return {'version': dbus.UInt32(4)}


Desktop(bus, '/org/freedesktop/portal/desktop')
print('ready', flush=True)
GLib.MainLoop().run()
