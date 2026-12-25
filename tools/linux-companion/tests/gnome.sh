#!/bin/bash
# T18-T23: what a GNOME Shell extension can do. bash tests/gnome.sh [test]
cd "$(dirname "$0")"; . ./lib.sh
one=$1; run() { [ -z "$one" ] || [ "$one" = "$1" ]; }
if run install; then say "T18 installing the extension by hand"
  gnome-extensions pack ../gnome/umodo-probe@umodo.app --force --out-dir /tmp && gnome-extensions install --force /tmp/umodo-probe@umodo.app.shell-extension.zip
  gnome-extensions enable umodo-probe@umodo.app 2>&1 || gsettings set org.gnome.shell enabled-extensions "['umodo-probe@umodo.app']"
  gsettings get org.gnome.shell enabled-extensions
fi
if run T18; then say "T18 after logging in again"; gnome-extensions info umodo-probe@umodo.app; fi
if run T19; then say "T19 answers"; window $T/w1.txt 4 --title one; "$ULP" gnome --repeat 100 | cut -c1-260; sleep 3; fi
if run T20; then say "T20 moving windows"; window $T/w1.txt 4 --title one; "$ULP" gnome --center | cut -c1-260; "$ULP" gnome | cut -c1-260; sleep 3; fi
if run T21; then say "T21 menu drawn by the shell"
  window $T/w1.txt 9 --title one
  ("$ULP" gnome-menu --seconds 5 > $T/m.txt 2>&1 &); sleep 2.8
  play "t:xy s300 KEY_ESC s400 t:zz"; sleep 5; cut -c1-200 $T/m.txt; typed $T/w1.txt; grep -E 'focus' $T/w1.txt | cut -c1-80
fi
if run T22; then say "T22 typing any character"
  window $T/w1.txt 5 --title one; "$ULP" gnome-type 'plain, not on the layout: é ñ € ✓' | cut -c1-200; sleep 4; typed $T/w1.txt
fi
if run T23; then say "T23 focus changes"
  ("$ULP" gnome-watch --seconds 7 > $T/f.txt 2>&1 &); sleep 0.5
  window $T/w1.txt 5 --title one; window $T/w2.txt 3 --title two; play "+KEY_LEFTALT KEY_TAB s300 -KEY_LEFTALT s300"; sleep 5; cut -c1-160 $T/f.txt
fi
