#!/usr/bin/env python3
"""The gestures of `ulp dive`, tried by a pretend user on a real desktop. Run as the logged-in user:

    python3 dive.py [always] [late | quick | speed] [verbose]
        always   the mice are grabbed for good and go on through copies, not only while the key is held
        late     only: the helper is slow, and a button comes before it has grabbed the mice
        quick    only: twelve times the key with a click right after it
        speed    only (KDE): the pointer speed that is set for a mouse also counts for its copy
        verbose  the helper writes down all it gets

Two windows of one app write down all they get, so that it shows what reaches an app and what doesn't.
"""
import glob, os, subprocess, sys, time

ULP = os.environ.get("ULP", os.path.expanduser("~/.local/bin/ulp"))
run = f"/run/user/{os.getuid()}"
os.environ.update(XDG_RUNTIME_DIR=run, DBUS_SESSION_BUS_ADDRESS=f"unix:path={run}/bus")
os.environ.setdefault("WAYLAND_DISPLAY", sorted(os.path.basename(p) for p in glob.glob(f"{run}/wayland-?"))[0])
T = os.path.expanduser("~/t")
os.makedirs(T, exist_ok=True)
ALWAYS = "always" in sys.argv[1:]
failed = []


class Log:
    """A program that writes to a file, and what it wrote since the last look."""

    def __init__(self, name, *cmd):
        self.path, self.pos = f"{T}/{name}.txt", 0
        self.proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=open(self.path, "w"), stderr=subprocess.STDOUT)

    def new(self):
        with open(self.path) as f:
            f.seek(self.pos)
            text = f.read()
            self.pos += len(text.encode())
        return [l.split(" ", 1)[1] for l in text.splitlines() if " " in l]

    def wait(self, what, seconds=6):
        got, end = [], time.time() + seconds
        while time.time() < end:
            got += self.new()
            if any(what in l for l in got):
                return got
            time.sleep(0.05)
        sys.exit(f"{self.path}: no {what!r} in {got}")


def check(name, ok, detail=""):
    """One result. What a stall of the virtual machine may have spoiled is tried again by `again`."""
    print(("ok    " if ok else "FAIL  ") + name + (f"   {detail}" if detail and not ok else ""), flush=True)
    if not ok:
        failed.append(name)


# With a .desktop file, the desktop takes both windows for one app.
desktop = os.path.expanduser("~/.local/share/applications/app.umodo.DiveTest.desktop")
os.makedirs(os.path.dirname(desktop), exist_ok=True)
with open(desktop, "w") as f:
    f.write(f"[Desktop Entry]\nType=Application\nName=Dive test\nExec={ULP} window --app-id app.umodo.DiveTest\n")
time.sleep(1.5)
user = subprocess.Popen(["sudo", ULP, "play", "--stdin"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
one = Log("one", ULP, "window", "--title", "one", "--seconds", "220", "--motion", "--app-id", "app.umodo.DiveTest")
one.wait("keyboard focus on")
two = Log("two", ULP, "window", "--title", "two", "--seconds", "220", "--motion", "--app-id", "app.umodo.DiveTest")
two.wait("keyboard focus on")
time.sleep(0.6)
helper = Log("helper", "sudo", ULP, "dive", "--stdin", "--seconds", "200", *(["--always"] if ALWAYS else []), *(["--late-ms", "120"] if "late" in sys.argv else []), *(["--verbose"] if "verbose" in sys.argv else []))
print(helper.wait("dive ready")[-1], flush=True)


def do(steps, settle=0.12):
    """Plays the steps and gives back what the two windows and the helper wrote, once nothing more comes."""
    user.stdin.write(steps + "\n")
    user.stdin.flush()
    while user.stdout.readline().strip() != "played":
        pass
    got = ([], [], [])
    quiet = 0
    while quiet < 2:
        time.sleep(settle)
        new = (one.new(), two.new(), helper.new())
        quiet = 0 if any(new) else quiet + 1
        for g, n in zip(got, new):
            g.extend(l for l in n if l != "frame shown")
    return got


def again(name, steps, ok, tries=3):
    """The virtual machines stall now and then, and then a key counts as held for long. So up to three tries."""
    for n in range(1, tries + 1):
        a, b, h = do(steps)
        try:
            good = ok(a, b, h)
        except (IndexError, ValueError):
            good = False
        if good:
            break
        print(f"      (try {n}: {(a, b, h)})")
    check(name + (f" (try {n})" if n > 1 else ""), good, (a, b, h))


def keys(lines):
    return [l for l in lines if l.startswith("key ")]


def typed(lines):
    return "".join(eval(l.split("Some(")[1][:-1]) for l in lines if l.startswith("key down") and "Some(" in l)


def points(lines):
    return [eval(l[l.index("("):]) for l in lines if l.startswith("pointer at") or l.startswith("pointer entered")]


def focus(a, b):
    return [n + l.split()[2] for n, w in (("one ", a), ("two ", b)) for l in w if l.startswith("keyboard focus")]


# The pointer goes over the window that has the keyboard, wherever the desktop put it.
where = None
for x, y in [(0.5, 0.5), (0.4, 0.4), (0.6, 0.6), (0.3, 0.3), (0.7, 0.7)]:
    a, b, _ = do(f"a{x},{y} m1,0 m-1,0 click")
    if any(l.startswith("button down") for l in b):
        # The kernel leaves out a position that is the same as before, so it goes there from beside it.
        where = f"a{x + 0.01},{y} a{x},{y}"
        break
print("window two is at", where)
do("t:x")

# The same movement without a key, to compare. It differs a little each time: the desktop makes fast movements longer.
move = " ".join(["m-12,1"] * 20)


def went(lines):
    p = points(lines)
    return p[-1][0] - p[0][0] if p else 0


def clean(a, b):
    """No key but Alt, no button and no change of focus in either window."""
    other = [l for l in keys(a) + keys(b) if "Alt_L" not in l and "NoSymbol" not in l and "VoidSymbol" not in l]
    return not other and not focus(a, b) and not [l for l in a + b if l.startswith(("button", "wheel"))]


def pressed(lines):
    return [" ".join(l.split(" at")[0].split()[:3]).replace("XK_", "") for l in lines if l.startswith(("key", "button"))]


if "speed" in sys.argv:
    # KWin keeps the speed by the mouse's name and numbers, so a copy with the same ones comes with it. The speed is set
    # while there is only the original, and the pointer then moves through the copy.
    def kwin(*args):
        return subprocess.run(["busctl", "--user", *args], capture_output=True, text=True).stdout.strip()

    def called(name):
        paths = [p for p in kwin("tree", "org.kde.KWin", "--list").split() if "/InputDevice/event" in p]
        return [p for p in paths if name in kwin("get-property", "org.kde.KWin", p, "org.kde.KWin.InputDevice", "name")]

    # Short enough to end inside of the window, also at the highest speed.
    short = " ".join(["m-4,0"] * 12)
    for speed in ("0", "-0.9", "0.9", "0"):
        helper.proc.stdin.close()
        helper.proc.wait()
        time.sleep(0.3)
        kwin("set-property", "org.kde.KWin", called("umodo-test mouse")[0], "org.kde.KWin.InputDevice", "pointerAcceleration", "d", "--", speed)
        alone = went(do(f"{where} s60 {short}")[1])
        helper = Log("helper", "sudo", ULP, "dive", "--always", "--stdin", "--seconds", "60")
        helper.wait("dive ready")
        mine = called("umodo-test mouse")
        got = [kwin("get-property", "org.kde.KWin", p, "org.kde.KWin.InputDevice", "pointerAcceleration") for p in mine]
        print(f"speed {speed}: the pointer went {alone:.0f} by the mouse itself, {went(do(f'{where} s60 {short}')[1]):.0f} by its copy; KWin has {len(mine)} mice of this name, with {got}")
elif "quick" in sys.argv:
    for _ in range(12):
        again("the key and a click right after it: both, in order", "+KEY_GRAVE +left s20 -left -KEY_GRAVE", lambda a, b, h: "key down grave" in pressed(b) and "button down 0x110" in pressed(b), 1)
elif "late" in sys.argv:
    again("a button before the mouse is grabbed: an ordinary drag", f"{where} +KEY_GRAVE s30 +left {move} -left s300 -KEY_GRAVE",
          lambda a, b, h: h == ["a button came before the mouse was grabbed: no gesture"] and pressed(b) == ["button down 0x110", "button up 0x110"])
    again("   and nothing sticks afterwards", f"{where} s60 click", lambda a, b, h: pressed(b) == ["button down 0x110", "button up 0x110"])
    again("   with the key still held, the next one is a gesture", f"{where} +KEY_GRAVE s30 +left {move} -left s300 +right {move} -right -KEY_GRAVE",
          lambda a, b, h: h[1] == "drag area Right" and pressed(b) == ["button down 0x110", "button up 0x110"])
else:
    plain = sorted(went(do(f"{where} s60 {move}")[1]) for _ in range(5))
    low, high = plain[0] * 1.08, plain[-1] / 1.08
    ways = []
    for name, held in (("area", "KEY_GRAVE"), ("app", "KEY_ESC")):
        for button in ("left", "right"):
            for alt in ("", "Alt first", "Alt second"):
                press = {"": f"+{held}", "Alt first": f"+KEY_LEFTALT s30 +{held}", "Alt second": f"+{held} s30 +KEY_LEFTALT"}[alt]
                want = f"drag {name} {button.capitalize()}{' new' if alt else ''}"

                def ok(a, b, h):
                    ways.append(went(b))
                    return len(h) == 2 and h[0] == want and h[1].startswith("let go at -260 ") and clean(a, b) and low <= went(b) <= high

                again(f"{held} + {button} drag" + (f", {alt}" if alt else ""), f"{where} s60 {press} s40 +{button} {move} -{button} s20 -{held}" + (" -KEY_LEFTALT" if alt else ""), ok)
    print(f"the pointer went {plain[0]:.0f} to {plain[-1]:.0f} without the key, {min(ways):.0f} to {max(ways):.0f} with it")

    again("Esc + wheel slides", f"{where} s60 +KEY_ESC w1 w1 w-1 s30 -KEY_ESC", lambda a, b, h: h == ["slide in", "slide in", "slide out"] and clean(a, b))
    again("the wheel alone scrolls", "w1 w-1", lambda a, b, h: len([l for l in b if l.startswith("wheel")]) == 2 and not h)
    again("the other key with the wheel: both ordinary", "+KEY_GRAVE w1 s20 -KEY_GRAVE", lambda a, b, h: len([l for l in b if l.startswith("wheel")]) == 1 and typed(b) == "`" and not h)
    again("typing it", "t:ab s30 KEY_GRAVE t:cd +KEY_LEFTSHIFT KEY_GRAVE -KEY_LEFTSHIFT", lambda a, b, h: typed(b) == "ab`cd~")
    again("fast typing keeps the order", "+KEY_GRAVE +KEY_A -KEY_GRAVE +KEY_B -KEY_A -KEY_B", lambda a, b, h: typed(b) == "`ab")
    again("Esc alone", "KEY_ESC", lambda a, b, h: pressed(b) == ["key down Escape", "key up Escape"])
    for k in ("KEY_GRAVE", "KEY_ESC"):
        again(f"{k} held and let go, nothing done: nothing typed", f"+{k} s600 -{k}", lambda a, b, h: clean(a, b) and not h)
        again(f"{k} held, a click without a drag: nothing", f"+{k} s400 +left s60 -left s40 -{k}", lambda a, b, h: clean(a, b) and not h)
    again("the key and a click right after it: both, in order", "+KEY_GRAVE +left s20 -left -KEY_GRAVE", lambda a, b, h: pressed(b)[:2] == ["key down grave", "button down 0x110"] and sorted(pressed(b)[2:]) == ["button up 0x110", "key up grave"] and not h)
    again("an ordinary drag afterwards", "+left m5,0 m5,0 -left", lambda a, b, h: pressed(b) == ["button down 0x110", "button up 0x110"] and not h)
    again("the key during an ordinary drag: no gesture", "+left s20 +KEY_GRAVE m9,0 m9,0 -KEY_GRAVE -left", lambda a, b, h: not h and pressed(b)[0] == "button down 0x110" and pressed(b)[-1] == "button up 0x110")
    again("the key may be let go during the drag", f"{where} +KEY_GRAVE s30 +left m-30,0 m-30,0 -KEY_GRAVE m-30,0 -left", lambda a, b, h: h[-1] == "let go at -90 after 3 movements" and clean(a, b))
    again("two gestures with the key held once", f"{where} +KEY_GRAVE s30 +left m-30,0 -left s200 +right m0,-30 -right s30 -KEY_GRAVE",
          lambda a, b, h: [x.split(" after")[0] for x in h] == ["drag area Left", "let go at -30", "drag area Right", "let go at 30"] and clean(a, b))
    again("a middle click during the gesture is left out", f"{where} +KEY_GRAVE s30 +left m-30,0 +middle s20 -middle m-30,0 -left s30 -KEY_GRAVE", lambda a, b, h: h[-1].startswith("let go at -60 ") and clean(a, b))
    # At the edge of the screen the pointer stops, and the gesture goes on.
    again("a gesture at the left edge of the screen", f"a0.01,0.5 a0.0,0.5 s60 +KEY_GRAVE s30 +left {move} -left -KEY_GRAVE", lambda a, b, h: h[-1].startswith("let go at -260 "))

    # The desktop's own shortcuts with these two keys still work when they are pressed as shortcuts.
    do(f"{where} s60 click")
    before, after = "two", "one"
    again("Alt+` still goes to the app's other window", "+KEY_LEFTALT s30 KEY_GRAVE s30 -KEY_LEFTALT", lambda a, b, h: {f"{n} {[f.split()[1] for f in focus(a, b) if f.startswith(n)][-1]}" for n in ("one", "two")} == {before + " off", after + " on"} and not h)
    do(f"{where} s60 click")
    if os.path.exists("/usr/bin/gnome-shell"):
        again("Alt+Esc still goes to the next window", "+KEY_LEFTALT s30 KEY_ESC s30 -KEY_LEFTALT", lambda a, b, h: len(focus(a, b)) >= 2 and not h)

user.stdin.close()
print(f"{len(failed)} failed", *failed, sep="\n   ", flush=True)
helper.proc.stdin.close()
helper.proc.wait()
print("\n".join(l for l in open(helper.path).read().splitlines() if "median" in l))
for w in (one, two):
    w.proc.kill()
os.remove(desktop)
