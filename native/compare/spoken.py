"""What a screen reader gets of the native app, for spoken.mjs: a command a line in, its answer as JSON out."""
import json
import sys

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

heard = []


def listen(event):
    if event.source.get_role_name() == "entry" or event.type.startswith("object:state-changed:focused"):
        what = event.any_data if isinstance(event.any_data, str) else None
        heard.append([event.type, event.detail1, event.detail2, what])


def settle():
    """Events come in the main loop."""
    context = GLib.MainContext.default()
    end = GLib.get_monotonic_time() + 200_000
    while GLib.get_monotonic_time() < end:
        while context.iteration(False):
            pass
        GLib.usleep(5000)


def everything(node):
    yield node
    for at in range(node.get_child_count()):
        child = node.get_child_at_index(at)
        if child:
            yield from everything(child)


def field():
    desktop = Atspi.get_desktop(0)
    for app in (desktop.get_child_at_index(at) for at in range(desktop.get_child_count())):
        for node in everything(app) if app else ():
            if node.get_state_set().contains(Atspi.StateType.EDITABLE):
                return node
    return None


def shown():
    desktop = Atspi.get_desktop(0)
    for app in (desktop.get_child_at_index(at) for at in range(desktop.get_child_count())):
        if app:
            app.clear_cache()
            yield from everything(app)


def told():
    """Everything that has a name, or that others are in."""
    def of(node):
        level = (node.get_attributes() or {}).get("level")
        return [node.get_role_name() + (level or ""), node.get_name()]
    return [of(node) for node in shown()]


def named(name):
    return next(node for node in shown() if node.get_name() == name and node.get_action_iface())


def look(node):
    text = node.get_text_iface()
    length = Atspi.Text.get_character_count(text)
    caret = Atspi.Text.get_caret_offset(text)
    selected = [Atspi.Text.get_selection(text, at) for at in range(Atspi.Text.get_n_selections(text))]
    parts = {}
    for name in ("CHAR", "WORD", "LINE"):
        part = Atspi.Text.get_string_at_offset(text, caret, getattr(Atspi.TextGranularity, name))
        parts[name.lower()] = part.content
    states = node.get_state_set()
    place = Atspi.Text.get_character_extents(text, caret, Atspi.CoordType.WINDOW)
    return {
        "name": node.get_name(),
        "role": node.get_role_name(),
        "text": Atspi.Text.get_text(text, 0, length),
        "caret": caret,
        "selected": [[one.start_offset, one.end_offset] for one in selected],
        "focused": states.contains(Atspi.StateType.FOCUSED),
        "lines": states.contains(Atspi.StateType.MULTI_LINE),
        "attributes": dict(node.get_attributes()),
        "place": [place.x, place.y, place.width, place.height],
        **parts,
    }


Atspi.init()
listener = Atspi.EventListener.new(listen)
for kind in ("text-changed", "text-caret-moved", "text-selection-changed", "state-changed:focused"):
    listener.register(f"object:{kind}")
for line in sys.stdin:
    command, *rest = json.loads(line)
    settle()
    try:
        node = field()
        if command == "all":
            answer = told()
        elif command == "press":
            answer = named(rest[0]).get_action_iface().do_action(0)
        elif command == "heard":
            answer = heard[:]
            heard.clear()
        elif node is None:
            answer = None
        elif command == "look":
            node.clear_cache()
            answer = look(node)
        elif command == "caret":
            answer = Atspi.Text.set_caret_offset(node.get_text_iface(), rest[0])
        elif command == "select":
            answer = Atspi.Text.set_selection(node.get_text_iface(), 0, *rest)
        elif command == "write":
            answer = Atspi.EditableText.set_text_contents(node.get_editable_text_iface(), rest[0])
    except (GLib.Error, AttributeError, TypeError) as error:
        answer = {"error": str(error)}
    print(json.dumps(answer), flush=True)
