# Shared by the unattended tests. Run inside the graphical session's user, also over SSH.
export XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus DISPLAY=${DISPLAY:-:0}
export WAYLAND_DISPLAY=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' | head -1)
ULP=${ULP:-$HOME/.local/bin/ulp}
T=$HOME/t; mkdir -p "$T"
say() { printf '\n== %s\n' "$*"; }
# window <log> <seconds> [options]: opens the logging window and waits until it has the keyboard
window() { local log=$1 s=$2; shift 2; ("$ULP" window --seconds "$s" "$@" > "$log" 2>&1 &); for _ in $(seq 40); do grep -q 'keyboard focus on' "$log" 2>/dev/null && break; sleep 0.05; done; sleep 0.15; }
# play <steps>: the pretend user, right away
play() { sudo "$ULP" play "$1"; }
# with <helper command> <steps>: the pretend user's devices exist before the helper starts looking for keyboards
with() { rm -f "$T/go" "$T/helper.txt"; sudo "$ULP" play "$2" --wait-file "$T/go" & local p=$!; sleep 0.6; sudo "$ULP" $1 > "$T/helper.txt" 2>&1 & local h=$!; sleep ${WARM:-1.3}; touch "$T/go"; wait $p; sleep 0.2; sudo pkill -INT -f "ulp ${1%% *}" 2>/dev/null; wait $h 2>/dev/null; cat "$T/helper.txt"; }
typed() { grep ' typed ' "$1" | sed 's/^[0-9]* //'; }
