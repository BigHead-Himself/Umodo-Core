#!/bin/bash
# What if a part of the daemon fails on Linux: do the keyboards come back?
#   bash crates/umodo-daemon/tests/linux-safe.sh
# Needs sudo without a password: only for test machines.
export XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
export WAYLAND_DISPLAY=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' | head -1)
[ -n "$XDG_CURRENT_DESKTOP" ] || export XDG_CURRENT_DESKTOP=$(systemctl --user show-environment | sed -n 's/^XDG_CURRENT_DESKTOP=//p')
cd "$(dirname "$0")/../../.."
daemon=${DAEMON:-target/release/umodo-daemon}; out=$HOME/t/safe; mkdir -p "$out"
start() { UMODO_KEYS_START="${1:-sudo -n}" "$daemon" > "$out/daemon.txt" 2>&1 & pid=$!; for _ in $(seq 60); do grep -q '^thread' "$out/daemon.txt" && break; sleep 0.05; done; helper=$(pgrep -x umodo-daemon -u root | tail -1); }
gone() { t=$(date +%s%N); for _ in $(seq 200); do sudo kill -0 "$helper" 2>/dev/null || break; sleep 0.05; done; echo "$(( ($(date +%s%N) - t) / 1000000 )) ms later: $(sudo kill -0 "$helper" 2>/dev/null && echo "the helper is STILL THERE" || echo "the helper is gone")"; }

echo "== the daemon is killed"; start; kill -9 $pid; gone
echo "== the helper is killed"; start; sudo kill -9 "$helper"; sleep 0.3; tail -1 "$out/daemon.txt"; kill -0 $pid && echo "the daemon goes on"; kill $pid
echo "== the helper's loop hangs"; start
sudo python3 -c "
import ctypes, sys, time
c = ctypes.CDLL(None, use_errno=True); c.ptrace.argtypes = [ctypes.c_long] * 4
if c.ptrace(16, int(sys.argv[1]), 0, 0): print('no', ctypes.get_errno())  # stops this one thread
time.sleep(8)" "$helper" & t=$(date +%s%N); for _ in $(seq 200); do grep -q 'loop hangs' "$out/daemon.txt" && break; sleep 0.05; done
echo "$(( ($(date +%s%N) - t) / 1000000 )) ms later: $(grep 'loop hangs' "$out/daemon.txt")"; kill $pid 2>/dev/null; wait
echo "== somebody else answers as the helper"; UMODO_KEYS_START=env timeout 5 "$daemon" 2>&1 | grep somebody
echo "== a long text, 5 seconds of typing"; python3 - "$daemon" <<'P'
import json, os, socket, subprocess, sys, time
path = os.environ["XDG_RUNTIME_DIR"] + "/umodo-long.sock"
if os.path.exists(path): os.remove(path)
door = socket.socket(socket.AF_UNIX); door.bind(path); door.listen(1)
h = subprocess.Popen(["sudo", "-n", sys.argv[1], "--keys", path])
line, _ = door.accept(); hear = line.makefile()
keymap = subprocess.run(["xkbcli", "compile-keymap", "--layout", "us"], capture_output=True, text=True).stdout
line.sendall(json.dumps({"Setup": {"triggers": [], "keymap": keymap}}).encode() + b"\n"); hear.readline()
t = time.time(); line.sendall(json.dumps({"Type": {"text": "✓" + "\t" * 4500, "layout": 0}}).encode() + b"\n")
print("typed to the end" if hear.readline() else "the helper ENDED meanwhile", f"after {time.time() - t:.1f} s")
hear.close(); line.close(); h.wait(); os.remove(path)
P
