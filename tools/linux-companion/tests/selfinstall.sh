#!/bin/bash
# T3, T4: one build installs itself without root; the helper's root step asks once.
# bash tests/selfinstall.sh <umodo binary> [T3|T3login|T4|remove]
cd "$(dirname "$0")"; . ./lib.sh
bin=$1; one=$2; run() { [ "$one" = "$1" ]; }
ID=app.umodo.Umodo; D=~/.local/share; desk=${XDG_CURRENT_DESKTOP:-$(pgrep -x gnome-shell >/dev/null && echo GNOME || echo KDE)}
shoot() { if [ "$desk" = GNOME ]; then "$ULP" gnome-shot --out "$1" >/dev/null; else "$ULP" shot --out "$1" >/dev/null; fi; }
if run T3; then say "T3 installing without root ($desk)"
  t=$(date +%s%N); mkdir -p $D/umodo/bin $D/applications $D/icons/hicolor/scalable/apps ~/.config/autostart
  cp "$bin" $D/umodo/bin/umodo.new && mv $D/umodo/bin/umodo.new $D/umodo/bin/umodo
  echo '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#8a63ff"/><path d="M18 16v20a14 14 0 0 0 28 0V16" fill="none" stroke="#46d9b4" stroke-width="9" stroke-linecap="round"/></svg>' > $D/icons/hicolor/scalable/apps/$ID.svg
  # StartupWMClass ties the window to this entry; a build whose window is called $ID doesn't need it.
  printf '[Desktop Entry]\nType=Application\nName=Umodo\nComment=Universal desktop app\nExec=%s/umodo/bin/umodo\nIcon=%s\nStartupWMClass=Umodo\nCategories=Utility;\n' $D $ID > $D/applications/$ID.desktop
  sed '/^Categories/a X-GNOME-Autostart-enabled=true' $D/applications/$ID.desktop > ~/.config/autostart/$ID.desktop
  update-desktop-database $D/applications 2>/dev/null; command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1
  echo "installed in $(( ($(date +%s%N) - t) / 1000000 )) ms"; desktop-file-validate $D/applications/$ID.desktop && echo "entry valid"
  if [ "$desk" = GNOME ]; then gtk-launch $ID; else systemd-run --user --quiet kioclient exec $D/applications/$ID.desktop; fi
  sleep 6; pgrep -a umodo | cut -c1-90; shoot $T/installed.png; pkill -x umodo
fi
if run T3login; then say "T3 after logging in"; pgrep -a -x umodo | cut -c1-90; ps -o etimes=,rss= -C umodo; shoot $T/login.png; fi
if run T4; then say "T4 the root step, once ($desk)"
  mkdir -p $D/umodo/root; cat > $D/umodo/root/step.sh <<'STEP'
#!/bin/sh
# What the helper needs from root: its program out of the user's reach, a service, a rule for the devices.
set -e
install -Dm755 "$1" /usr/local/lib/umodo/umodo-helper
printf '[Unit]\nDescription=Umodo keyboard helper (test)\n[Service]\nExecStart=/usr/local/lib/umodo/umodo-helper hotkey --seconds 100000\n[Install]\nWantedBy=multi-user.target\n' > /etc/systemd/system/umodo-helper-test.service
printf 'KERNEL=="uinput", GROUP="input", MODE="0660", OPTIONS+="static_node=uinput"\n' > /etc/udev/rules.d/70-umodo-test.rules
udevadm control --reload; systemctl daemon-reload; systemctl enable --now umodo-helper-test.service
STEP
  chmod +x $D/umodo/root/step.sh; date +%s%N > $T/t4; (systemd-run --user --quiet --wait pkexec $D/umodo/root/step.sh $ULP; echo "pkexec ended with $? after $(( ($(date +%s%N) - $(cat $T/t4)) / 1000000 )) ms") > $T/t4.txt 2>&1 &
  sleep 3; shoot $T/pkexec.png; play "t:${PASSWORD:-umodo} s200 KEY_ENTER"; sleep 3; cat $T/t4.txt
  systemctl is-active umodo-helper-test.service; systemctl is-enabled umodo-helper-test.service; ls -l /dev/uinput /usr/local/lib/umodo | cut -c1-100
fi
if run remove; then say "removing it all"
  sudo systemctl disable --now umodo-helper-test.service; sudo rm -rf /etc/systemd/system/umodo-helper-test.service /etc/udev/rules.d/70-umodo-test.rules /usr/local/lib/umodo; sudo systemctl daemon-reload; sudo udevadm control --reload
  rm -rf $D/umodo $D/applications/$ID.desktop $D/icons/hicolor/scalable/apps/$ID.svg ~/.config/autostart/$ID.desktop; echo removed
fi
