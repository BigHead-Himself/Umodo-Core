#!/bin/bash
# Umodo on a Linux desktop, worked by a pretend user, above a window that writes down what it gets (both by `ulp`, from
# tools/linux-companion).
#   bash tools/try/linux.sh <folder with umodo, umodo-keys and umodo-demo> [folder for pictures]
# Needs sudo without a password: only for test machines.
export XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
export WAYLAND_DISPLAY=$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' | head -1)
[ -n "$XDG_CURRENT_DESKTOP" ] || export XDG_CURRENT_DESKTOP=$(systemctl --user show-environment | sed -n 's/^XDG_CURRENT_DESKTOP=//p')
bin=$1; out=${2:-$HOME/t/umodo}; ulp=${ULP:-$HOME/.local/bin/ulp}; home=$out/home
mkdir -p "$out"; rm -f "$out"/*.png
good=0; bad=0
# A busy machine is slower: what isn't so at once may be a moment later.
soon() { for _ in $(seq 30); do eval "$1" && return 0; sleep 0.05; done; return 1; }
check() { if soon "$2"; then good=$((good + 1)); echo "ok    $1"; else bad=$((bad + 1)); echo "WRONG $1"; fi; }
# What the window below got, without Esc.
typed() { sed -n 's/.* key down .* Some("\(.*\)")$/\1/p' "$out/window.txt" | tr -d '\n' | sed 's/\\u{1b}//g'; }
shot() { "$ulp" ${SHOT:-shot} --out "$out/$1.png" > /dev/null 2>&1; }
until_is() { for _ in $(seq 40); do eval "$1" && return; sleep 0.1; done; echo "never came: $1"; }
at() { echo "$1 $2 ${SCREEN:-1280x800}" | tr x ' ' | awk '{ printf "a%.5f,%.5f", $1 / $3, $2 / $4 }'; }
u() { timeout 10 "$bin/umodo" --home "$home" "$@" 2>&1; }
world() { u ask world | tr -d ' \n'; }
# A place in the window below that no menu covers: every desktop puts it somewhere else.
below() { world | sed -n 's/.*"title":"notesoftoday","rect":\[\(-\?[0-9]*\),-\?[0-9]*,[0-9]*,\([0-9]*\)\].*/\1 \2/p' | { read -r left bottom; at $((left + 60)) $((bottom - 60)); }; }

[ -d "$home" ] || "$bin/umodo-demo" "$home" > "$out/demo.txt" 2>&1
coproc user { sudo "$ulp" play --stdin; }
play() { echo "$1" >&"${user[1]}"; read -r -u "${user[0]}" _; }
play "s1000"
"$ulp" window --seconds ${SECONDS_UP:-60} --title "notes of today" > "$out/window.txt" 2>&1 < /dev/null &
window=$!
until_is 'grep -q "keyboard focus on" "$out/window.txt"'
play "KEY_A s50"; [ "$(typed)" = a ] || play "KEY_CAPSLOCK"
UMODO_KEYS_START="sudo -n" "$bin/umodo" --home "$home" --hidden > "$out/umodo.txt" 2>&1 < /dev/null &
pid=$!
until_is 'world | grep -q "\"hotkeys\":true"'
u ask set '{"app": "umodo", "name": "hotkeys-on", "value": true}' > /dev/null
# It is busy with finding out what there is.
sleep 1.5
check "it knows the window in front" 'world | grep -q "\"window\":\"notesoftoday\""'
check "and lists it" 'world | grep -q "\"title\":\"notesoftoday\""'

menu="+KEY_CAPSLOCK KEY_Q -KEY_CAPSLOCK"
play "$(at 512 320) $menu s500"; shot 1-menu
check "CapsLock+Q opens Umodo's menu" 'world | grep -q "\"menus\":\[\"Umodo\""'
play "KEY_ESC s150"
check "Esc closes it" 'world | grep -q "\"menus\":\[\]"'
check "the window below never lost the keyboard" '! grep -q "focus off" "$out/window.txt"'
check "and got none of these keys" '[ "$(typed | tr A a)" = a ]'
play "KEY_CAPSLOCK t:abc KEY_CAPSLOCK t:d s100"
check "Caps Lock alone still does its own job" '[[ "$(typed)" == *ABCd ]]'
play "$menu s300 $(below) click s200 t:x s100"
check "a click elsewhere closes the menu" 'world | grep -q "\"menus\":\[\]" && [[ "$(typed)" == *x ]]'
play "$(at 512 320) +KEY_CAPSLOCK KEY_W -KEY_CAPSLOCK s500"; shot 2-windows
check "the open windows are a menu" 'world | grep -q "\"menus\":\[\"Windows\""'
play "KEY_ESC s100"
u run umodo:type 'text=typed: {ok}' > /dev/null; sleep 0.3
check "a doo types text" '[[ "$(typed)" == *"typed: {ok}" ]]'
u ask copy '{"text": "from Umodo"}' > /dev/null; sleep 0.2
check "it copies text" '[ "$(u ask clip)" = "from Umodo" ]'
if command -v wl-copy > /dev/null; then
  check "for other programs too" '[ "$(wl-paste -n)" = "from Umodo" ]'
  printf 'from another' | wl-copy; sleep 0.3
  check "and has what others copy" '[ "$(u ask clip)" = "from another" ]'
fi
u open explorer > /dev/null; sleep 3; shot 3-explorer
check "its own window opens" 'world | grep -q "\"app\":\"umodo\""'
u run umodo:arrange-window 'window=notes of today' how=left > "$out/arrange.txt"; sleep 0.6; shot 4-arranged
check "it arranges windows" 'world | grep -oE "\"title\":\"notesoftoday\"" > /dev/null'
free=$(below)
t=$(date +%s%N); u quit > /dev/null; while kill -0 $pid 2> /dev/null && [ $(($(date +%s%N) - t)) -lt 4000000000 ]; do sleep 0.02; done
echo "it took $((($(date +%s%N) - t) / 1000000)) ms to end"
check "it ends" '! kill -0 $pid 2> /dev/null'
play "$free click s200 t:end s100"
check "and the keyboard is free again" '[[ "$(typed)" == *end ]]'
echo; echo "typed below: $(typed)"; echo "$good right, $bad wrong"
grep -v "^$" "$out/umodo.txt" | head -20
kill $pid $window 2>/dev/null; eval "exec ${user[1]}>&-"; [ $bad = 0 ]
