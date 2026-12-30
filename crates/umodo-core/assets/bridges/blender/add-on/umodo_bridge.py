"""The bridge between Blender and Umodo.

It lies in Blender's folder for scripts that run at the start, and connects to Umodo on this computer. It says which
editor the mouse is over and which mode is on, and does what Umodo asks for. Lines of JSON go both ways.
"""

import json
import os
import queue
import socket
import sys
import threading
import time

import bpy

asked = queue.Queue()
link = None
said = None
stop = threading.Event()

EDITORS = {
    "VIEW_3D": "view-3d", "DOPESHEET_EDITOR": "dopesheet", "GRAPH_EDITOR": "graph", "NLA_EDITOR": "nla",
    "NODE_EDITOR": "node", "SEQUENCE_EDITOR": "sequencer", "IMAGE_EDITOR": "image", "CLIP_EDITOR": "clip",
    "TEXT_EDITOR": "text", "CONSOLE": "console", "INFO": "info", "OUTLINER": "outliner", "PROPERTIES": "properties",
    "FILE_BROWSER": "files", "SPREADSHEET": "spreadsheet", "PREFERENCES": "preferences", "TOPBAR": "top-bar",
    "STATUSBAR": "status-bar",
}


def place():
    """Where Umodo listens, and the word that has to be said first."""
    try:
        with open(os.path.join(os.path.dirname(os.path.realpath(__file__)), "umodo-place.json"), encoding="utf-8") as f:
            with open(json.load(f)["file"], encoding="utf-8") as g:
                return json.load(g)
    except (OSError, ValueError, KeyError):
        return None


def say(what):
    if link is not None:
        try:
            link.sendall((json.dumps(what) + "\n").encode())
        except OSError:
            pass


def talk():
    """Keeps the connection, in a thread of its own. Nothing of Blender is touched here."""
    global link, said
    while not stop.is_set():
        p = place()
        try:
            if p is None:
                raise OSError
            s = socket.create_connection(("127.0.0.1", p["port"]), timeout=2)
            s.settimeout(None)
            s.sendall((json.dumps({"word": p["word"], "bridge": "blender", "hello": {"version": bpy.app.version_string}}) + "\n").encode())
            said = None
            link = s
            for line in s.makefile(encoding="utf-8"):
                asked.put(line)
        except (OSError, ValueError):
            pass
        link = None
        stop.wait(4)


# ----- what is under the mouse ---------------------------------------------------------------------------------------

def pointer(window):
    """Where the mouse is in a window of Blender, in its own points from the lower left corner. None: not known."""
    if sys.platform != "win32":
        return None
    import ctypes
    from ctypes import wintypes
    u = ctypes.windll.user32
    u.WindowFromPoint.argtypes = [wintypes.POINT]
    u.WindowFromPoint.restype = wintypes.HWND
    p = wintypes.POINT()
    u.GetCursorPos(ctypes.byref(p))
    h = u.WindowFromPoint(p)
    pid = wintypes.DWORD()
    u.GetWindowThreadProcessId(h, ctypes.byref(pid))
    if pid.value != os.getpid():
        return None
    r = wintypes.RECT()
    u.GetClientRect(h, ctypes.byref(r))
    if abs(r.right - window.width) > 2 or abs(r.bottom - window.height) > 2:
        return None
    u.ScreenToClient(h, ctypes.byref(p))
    return p.x, window.height - p.y


def under_mouse():
    """The window, area and region that the mouse is over."""
    for w in bpy.context.window_manager.windows:
        at = pointer(w)
        if at is None:
            continue
        for a in w.screen.areas:
            if a.x <= at[0] < a.x + a.width and a.y <= at[1] < a.y + a.height:
                r = next((r for r in a.regions if r.type == "WINDOW"), None)
                return w, a, r
    return None


def contexts():
    out = []
    u = under_mouse()
    if u:
        out.append("blender:over/" + EDITORS.get(u[1].type, u[1].type.lower().replace("_", "-")))
    mode = getattr(bpy.context, "mode", "OBJECT")
    out.append("blender:mode/" + mode.lower().split("_")[0])
    o = getattr(bpy.context.view_layer.objects, "active", None) if bpy.context.view_layer else None
    if o:
        out.append("blender:type/" + o.type.lower())
    s = bpy.context.screen or (bpy.context.window_manager.windows[0].screen if bpy.context.window_manager.windows else None)
    if s and s.is_animation_playing:
        out.append("blender:playing")
    if bpy.app.is_job_running("RENDER"):
        out.append("blender:rendering")
    return out


# ----- what it can do ------------------------------------------------------------------------------------------------

def plain(v):
    """Something that fits into JSON."""
    try:
        json.dumps(v)
        return v
    except (TypeError, ValueError):
        return [plain(x) for x in v] if hasattr(v, "__iter__") and not isinstance(v, str) else str(v)


def in_editor(f):
    """Runs something as if it came from the editor under the mouse."""
    u = under_mouse()
    if u:
        with bpy.context.temp_override(window=u[0], area=u[1], region=u[2]):
            return f()
    for w in bpy.context.window_manager.windows:
        a = next((a for a in w.screen.areas if a.type == "VIEW_3D"), None)
        if a:
            with bpy.context.temp_override(window=w, area=a, region=next(r for r in a.regions if r.type == "WINDOW")):
                return f()
    return f()


def run_python(w):
    room = {"bpy": bpy, "result": None}
    in_editor(lambda: exec(compile(w["code"], "umodo", "exec"), room))
    return {"value": plain(room["result"])}


def operator(w):
    kind, name = w["name"].removeprefix("bpy.ops.").split("(")[0].split(".")
    r = in_editor(lambda: getattr(getattr(bpy.ops, kind), name)("INVOKE_DEFAULT", **(w.get("with") or {})))
    bpy.ops.ed.undo_push(message=w["name"])
    return {"value": sorted(r)}


def render(w):
    s = bpy.context.scene
    was = s.render.filepath
    s.render.filepath = w["to"]
    try:
        bpy.ops.render.render(write_still=True)
    finally:
        s.render.filepath = was
    return {"file": w["to"]}


def editor(w):
    u = under_mouse()
    if not u:
        raise RuntimeError("The mouse isn't over an editor")
    u[1].type = next(k for k, v in EDITORS.items() if v == w["to"])
    return {}


def frame(w):
    bpy.context.scene.frame_set(int(w["to"]))
    return {}


def objects(_):
    a = bpy.context.view_layer.objects.active
    return {"objects": [{"name": o.name, "type": o.type.lower(), "selected": o.select_get(), "active": o == a, "hidden": o.hide_get()} for o in bpy.context.view_layer.objects]}


DOES = {"ping": lambda w: {}, "run-python": run_python, "operator": operator, "render": render, "editor": editor, "frame": frame, "objects": objects}


def tick():
    """Runs in Blender's own thread, some times a second."""
    global said
    while True:
        try:
            m = json.loads(asked.get_nowait())
        except queue.Empty:
            break
        except ValueError:
            continue
        if "id" not in m:
            continue
        try:
            if m["run"] not in DOES:
                raise RuntimeError(f"The bridge to Blender doesn't know \"{m['run']}\"")
            say({"id": m["id"], "gives": DOES[m["run"]](m.get("with") or {})})
        except Exception as e:
            say({"id": m["id"], "problem": f"{type(e).__name__}: {e}"})
    if link is None:
        return 1.0
    try:
        now = contexts()
    except (AttributeError, IndexError, ReferenceError, RuntimeError):
        now = []
    if now != said:
        said = now
        say({"contexts": now, "variables": {"file": os.path.basename(bpy.data.filepath), "scene": bpy.context.scene.name if bpy.context.scene else ""}})
    return 0.08


def register():
    if bpy.app.background and "umodo" not in sys.argv:
        return
    stop.clear()
    threading.Thread(target=talk, name="Umodo", daemon=True).start()
    bpy.app.timers.register(tick, first_interval=1.0, persistent=True)


def unregister():
    stop.set()
    if link is not None:
        link.close()
    if bpy.app.timers.is_registered(tick):
        bpy.app.timers.unregister(tick)
