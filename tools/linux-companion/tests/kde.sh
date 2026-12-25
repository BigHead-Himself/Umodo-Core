#!/bin/bash
# T10-T17: what a KWin script and the layer shell can do. bash tests/kde.sh [test]
cd "$(dirname "$0")"; . ./lib.sh
one=$1; run() { [ -z "$one" ] || [ "$one" = "$1" ]; }
cursor() { "$ULP" kwin | grep -o 'cursor {.*'; }
if run T11; then say "T11 activations pushed"
  (sleep 0.5; "$ULP" kwin --watch 7 > $T/watch.txt 2>&1 &)
  window $T/w1.txt 7 --title one; window $T/w2.txt 4 --title two
  play "+KEY_LEFTALT KEY_TAB s300 -KEY_LEFTALT s400"
  sleep 5; grep activated $T/watch.txt | cut -c1-110
fi
if run T12; then say "T12 moving windows"
  window $T/w1.txt 4 --title one; "$ULP" kwin --center | grep -E 'active|centered' | cut -c1-190; sleep 3.2
fi
if run T13; then say "T13 installed script, asked over D-Bus and by its shortcut"
  if [ ! -d ~/.local/share/kwin/scripts/umodo-probe ]; then
    kpackagetool6 --type=KWin/Script -i ../kwin/umodo-probe
    kwriteconfig6 --file kwinrc --group Plugins --key umodo-probeEnabled true
    (qdbus6 org.kde.KWin /KWin reconfigure || busctl --user call org.kde.KWin /KWin org.kde.KWin reconfigure) >/dev/null; sleep 1
  fi
  "$ULP" kwin-invoke --repeat 50 | cut -c1-200
  ("$ULP" listen --seconds 5 > $T/listen.txt 2>&1 &); sleep 0.4
  window $T/w1.txt 3 --title one
  play "+KEY_LEFTMETA +KEY_LEFTCTRL KEY_U -KEY_LEFTCTRL -KEY_LEFTMETA"
  sleep 4; cut -c1-170 $T/listen.txt
fi
if run T14; then say "T14 menu without taking the focus"
  window $T/w1.txt 5 --title one
  ("$ULP" overlay --x 500 --y 300 --seconds 3 > $T/o.txt 2>&1 &); sleep 0.8
  play "t:typed_below"; sleep 0.3; $SHOT 2>/dev/null
  sleep 3.6; cat $T/o.txt; typed $T/w1.txt; grep -c 'focus off' $T/w1.txt | sed 's/^/focus lost by the window: /'
fi
if run T14f; then say "T14 over a full-screen window"
  window $T/w1.txt 5 --title one --fullscreen --color FF106020
  ("$ULP" overlay --x 500 --y 300 --seconds 3 > $T/o.txt 2>&1 &); sleep 1.2; $SHOT 2>/dev/null; sleep 3; tail -2 $T/o.txt
fi
if run T15; then say "T15 keyboard and click-through modes"
  window $T/w1.txt 8 --title one
  ("$ULP" overlay --x 500 --y 300 --keyboard exclusive --seconds 3 > $T/o.txt 2>&1 &); sleep 0.8
  play "t:xy KEY_ESC s200 t:zz"; sleep 0.4; cat $T/o.txt; echo "-- click-through"
  ("$ULP" overlay --x 500 --y 300 --click-through --seconds 3 > $T/o.txt 2>&1 &); sleep 0.8
  play "a0.5,0.5 s50 click"; sleep 3; cat $T/o.txt; sleep 1.4; typed $T/w1.txt; grep button $T/w1.txt
fi
if run T16; then say "T16 pointer from a full-screen layer, mouse not moved"
  play "a0.3,0.7"; cursor
  "$ULP" overlay --fullscreen --seconds 2
fi
if run T17; then say "T17 absolute pointer moves through uinput"
  for p in 0.1,0.1 0.9,0.5 0.25,0.75; do play "a$p"; echo "$p -> $(cursor)"; done
fi
