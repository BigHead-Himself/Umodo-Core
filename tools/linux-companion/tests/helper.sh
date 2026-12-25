#!/bin/bash
# T5-T9 and the navigation keys: the keyboard helper, below any desktop. bash tests/helper.sh [test]
cd "$(dirname "$0")"; . ./lib.sh
one=$1; run() { [ -z "$one" ] || [ "$one" = "$1" ]; }
if run T6; then say "T6 prefix hotkey through a grab"
  window $T/w.txt 7
  led() { cat /sys/class/leds/*::capslock/brightness 2>/dev/null | tr '\n' ' '; }
  echo "Caps Lock lights before: $(led)"
  with "hotkey --seconds 5" "t:abc +KEY_CAPSLOCK KEY_SPACE -KEY_CAPSLOCK t:Def KEY_CAPSLOCK t:gh s300 KEY_CAPSLOCK t:ij +KEY_LEFTCTRL KEY_C -KEY_LEFTCTRL +KEY_X s700 -KEY_X"
  sleep 3; typed $T/w.txt; grep -c 'CAPS-LOCK-ON' $T/w.txt | sed 's/^/modifier events with Caps Lock on: /'
fi
if run T6led; then say "T6 Caps Lock light while grabbed"
  window $T/w.txt 5
  ( sleep 3.1; echo "lights while Caps Lock is on: $(for f in /sys/class/leds/*::capslock; do echo -n "$(basename $f)=$(cat $f/brightness) "; done)" ) &
  with "hotkey --seconds 4" "KEY_CAPSLOCK s1500 KEY_CAPSLOCK" > /dev/null; wait
fi
if run T7; then say "T7 hotstrings, --grab"
  window $T/w.txt 6
  with "hotstring --layout ${LAYOUT:-us} --grab --seconds 4" "t:so_btw_ s200 t:x_umd. s200 t:_ckm_ s200 t:btw s60 +KEY_LEFTSHIFT +KEY_1 s120 -KEY_1 KEY_A -KEY_LEFTSHIFT s200 t:_end"
  sleep 2.2; typed $T/w.txt
fi
if run T8; then say "T8 typing through uinput, layout ${LAYOUT:-us}"
  window $T/w.txt 4
  sudo $ULP type "${TEXT:-Hello, AltGr: @ € ñ, not on the layout: ✓}" --layout ${LAYOUT:-us} --delay-ms 100
  sleep 4.2; typed $T/w.txt
fi
if run T9; then say "T9 lock screen"
  s=$(loginctl list-sessions --no-legend | awk '/seat0/{print $1; exit}')
  ( sleep 1.0; loginctl lock-session $s; sleep 1.2; echo "LockedHint while locked: $(loginctl show-session $s -p LockedHint --value)" ) &
  WARM=2.6 with "hotkey --seconds 5" "+KEY_CAPSLOCK KEY_SPACE -KEY_CAPSLOCK" ; wait
  loginctl unlock-session $s; sleep 1; echo "LockedHint after: $(loginctl show-session $s -p LockedHint --value)"
fi
if run NAV; then say "Tab and CapsLock with the wheel, mouse not grabbed"
  window $T/w.txt 9
  with "nav --seconds 6" "a0.5,0.5 t:ab +KEY_TAB w-1 w-1 w1 -KEY_TAB t:cd +KEY_CAPSLOCK w-1 -KEY_CAPSLOCK t:ef +KEY_LEFTCTRL +KEY_TAB w-1 -KEY_TAB -KEY_LEFTCTRL KEY_TAB t:gh +KEY_TAB +KEY_I -KEY_TAB -KEY_I KEY_CAPSLOCK t:jk KEY_CAPSLOCK t:l +KEY_TAB s800 -KEY_TAB t:m w1"
  sleep 3; typed $T/w.txt; echo "wheel events that also reached the window: $(grep -c wheel $T/w.txt)"
fi
if run NAVG; then say "Tab and CapsLock with the wheel, mouse grabbed"
  window $T/w.txt 9 --motion
  M=$(for i in $(seq 60); do printf 'm2,1 '; done)
  with "nav --seconds 6 --grab-mouse" "a0.45,0.45 t:ab +KEY_TAB w-1 w-1 w1 -KEY_TAB t:cd +KEY_CAPSLOCK w-1 -KEY_CAPSLOCK t:ef $M w1 click"
  sleep 3; typed $T/w.txt; echo "wheel events that also reached the window: $(grep -c wheel $T/w.txt); motions $(grep -c 'pointer at' $T/w.txt); clicks $(grep -c 'button down' $T/w.txt)"
fi
