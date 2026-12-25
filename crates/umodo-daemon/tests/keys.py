"""The keyboard helper alone: this script plays the daemon and has it type.
    python3 crates/umodo-daemon/tests/keys.py [layout] [path of umodo-daemon]
Run in a graphical session with tools/linux-companion's window open to see the
text, or let it open one itself. Needs sudo without a password: only for test
machines."""
import json, os, re, socket, subprocess, sys, tempfile, time

layout = sys.argv[1] if len(sys.argv) > 1 else "us"
daemon = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else "target/release/umodo-daemon")
ulp = os.path.expanduser("~/.local/bin/ulp")
TEXT = {"us": "Umodo, Type it: {a|b} ~1", "es": "Mañana: ¿Ñ o ç? {a|b} @", "fr": "Voilà ça, 100 % été", "de": "Größe Über: 5 €"}[layout]

keymap = subprocess.run(["xkbcli", "compile-keymap", "--layout", layout], capture_output=True, text=True, check=True).stdout
log = tempfile.NamedTemporaryFile("w+", suffix=".txt")
window = subprocess.Popen([ulp, "window", "--seconds", "12", "--title", "keys"], stdout=log, stderr=log)
path = os.path.join(os.environ["XDG_RUNTIME_DIR"], "umodo-keys-test.sock")
if os.path.exists(path):
    os.remove(path)
door = socket.socket(socket.AF_UNIX)
door.bind(path)
door.listen(1)
helper = subprocess.Popen(["sudo", "-n", daemon, "--keys", path])
line, _ = door.accept()
say = lambda m: line.sendall(json.dumps(m).encode() + b"\n")
hear = line.makefile()
say({"Setup": {"triggers": [{"Combo": {"prefix": 0x14, "key": 0x20}}], "keymap": keymap}})
print("helper:", hear.readline().strip())


def typed():
    text = open(log.name, encoding="utf-8").read()
    return "".join(json.loads(m) if not m.startswith('"\\u{') else "" for m in re.findall(r"key down .* Some\((\".*\")\)", text))


def tap(code, down=True, up=True):
    say({"Send": {"keys": [[code, True]] * down + [[code, False]] * up}})


time.sleep(1)
right = True
for case, before, after in [("plain", None, None), ("with Caps Lock on", lambda: tap(0x14), lambda: tap(0x14)), ("while Ctrl is held", lambda: tap(0xA2, up=False), lambda: tap(0xA2, down=False))]:
    start = typed()
    if before:
        before()
        time.sleep(0.3)
    t = time.time()
    say({"Type": {"text": TEXT, "layout": 0}})
    time.sleep(0.7)
    if after:
        after()
        time.sleep(0.2)
    got = typed()[len(start):]
    right &= got == TEXT
    print("ok   " if got == TEXT else "WRONG", case, repr(got))
say({"Type": {"text": "✓", "layout": 0}})
print("a character without a key:", hear.readline().strip())
hear.close()
line.close()
print("the helper ends with its daemon:", helper.wait(5))
door.close()
os.remove(path)
window.wait()
sys.exit(not right)
