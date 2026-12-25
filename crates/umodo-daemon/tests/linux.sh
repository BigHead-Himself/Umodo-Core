#!/bin/bash
# Gate 3: the whole chain of the daemon on a Linux desktop, with a pretend user
# and a window that writes down what it gets (both from tools/linux-companion).
#   bash crates/umodo-daemon/tests/linux.sh [folder for pictures]
# Needs sudo without a password: only for test machines.
export XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
export WAYLAND_DISPLAY=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' | head -1)
[ -n "$XDG_CURRENT_DESKTOP" ] || export XDG_CURRENT_DESKTOP=$(systemctl --user show-environment | sed -n 's/^XDG_CURRENT_DESKTOP=//p')
cd "$(dirname "$0")/../../.."
ulp=${ULP:-$HOME/.local/bin/ulp}; daemon=${DAEMON:-target/release/umodo-daemon}; out=${1:-$HOME/t/gate3}; mkdir -p "$out"
good=0; bad=0
check() { if eval "$2"; then good=$((good + 1)); echo "ok    $1"; else bad=$((bad + 1)); echo "WRONG $1"; fi; }
typed() { sed -n 's/.* key down .* Some("\(.*\)")$/\1/p' "$out/window.txt" | tr -d '\n'; }
shot() { "$ulp" ${SHOT:-shot} --out "$out/$1.png" > /dev/null 2>&1; }
until_is() { for _ in $(seq 100); do grep -q "$1" "$2" && return; sleep 0.05; done; echo "never came: $1"; }
# at <x> <y>: a move to a point of the screen, which is SCREEN large
at() { echo "$1 $2 ${SCREEN:-1280x800}" | tr x ' ' | awk '{ printf "a%.5f,%.5f", $1 / $3, $2 / $4 }'; }
menu="+KEY_CAPSLOCK KEY_SPACE -KEY_CAPSLOCK"
times() { sed -n 's/^menu on screen \([0-9.]*\).*/\1/p' "$out/daemon.txt"; }

# One pretend user for the whole test.
coproc user { sudo "$ulp" play --stdin; }
play() { echo "$1" >&"${user[1]}"; read -r -u "${user[0]}" _; }
play "s1000"
("$ulp" window --seconds 40 --title "notes of today" > "$out/window.txt" 2>&1 &)
until_is 'keyboard focus on' "$out/window.txt"
play "KEY_A s50"; [ "$(typed)" = a ] || play "KEY_CAPSLOCK"
UMODO_TIMES=1 UMODO_KEYS_START="sudo -n" "$daemon" > "$out/daemon.txt" 2>&1 &
pid=$!; until_is '^thread' "$out/daemon.txt"
today=$(date +%F)

play "$(at 512 320) $menu s400 KEY_A s500"; shot menu
check "the menu opens at the pointer" '[ "$(times | wc -l)" = 1 ]'
check "a doo gets the window's title and gives its output" 'grep -q "Ok(\"NOTES OF TODAY\")" "$out/daemon.txt"'
play "KEY_D s200"; shot about
check "it knows the window below" 'grep -q "ulp · class" "$out/daemon.txt"'
play "KEY_ESC s100"
check "the window below never lost the keyboard" '! grep -q "focus off" "$out/window.txt"'
check "and got none of these keys" '[ "$(typed | tr A a)" = a ]'
play "$menu KEY_S s400"
check "an item typed at once types the date below" '[[ "$(typed)" == ?"$today" ]]'
play "+KEY_LEFTCTRL +KEY_LEFTALT KEY_SPACE -KEY_LEFTALT -KEY_LEFTCTRL s200 t:hello s100"
check "another key closes the menu and is typed" '[[ "$(typed)" == *"$today"hello ]] && [ "$(times | wc -l)" = 3 ]'
play "KEY_CAPSLOCK t:abc KEY_CAPSLOCK t:d s100"
check "Caps Lock alone still does its own job" '[[ "$(typed)" == *helloABCd ]]'
play "$menu s200 $(at 560 422) s100"; shot hover
play "click s400"
check "the mouse chooses as well" '[[ "$(typed)" == *"d$today" ]]'
play "$(at 512 320) $menu s200 $(at 384 240) click s200 t:x s100"
check "a click elsewhere closes the menu" '[[ "$(typed)" == *x ]]'
sudo "$ulp" play "$menu s300 KEY_ESC t:y" --delay-ms 1500
check "a keyboard plugged in later works too" '[[ "$(typed)" == *xy ]] && [ "$(times | wc -l)" = 6 ]'
for _ in $(seq 20); do play "$menu s150 KEY_ESC s50"; done
all=$(times | tail -20 | sort -n | tr '\n' ' ')
play "$(at 512 320) $menu s200 KEY_DOWN KEY_DOWN KEY_DOWN KEY_ENTER s500"
check "arrows and Enter choose: the daemon has ended" '! kill -0 $pid 2>/dev/null'
play "t:end s100"
check "and the keyboard is free again" '[[ "$(typed)" == *end ]]'
echo; echo "from the key to the menu on the screen, ms, 20 times: $all"
echo "typed below: $(typed)"; echo "$good right, $bad wrong"
kill $pid 2>/dev/null; eval "exec ${user[1]}>&-"; [ $bad = 0 ]
