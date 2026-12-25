# linux-companion: probes for Umodo on Linux

Research tools (2026-12-13) for the note *Linux one build plus companion - restrictions, GPU, sharing* (N-ALL, `UMOD/Research`). They test, on a real Linux install, the assumptions of the "one self-installed build plus companions" design: a keyboard helper below the desktop, a KWin script on KDE, an unlisted Shell extension on GNOME, and a layer-shell overlay.

**Run on 2026-12-25** in two virtual machines: [KDE Plasma](results/2026-12-25-kde.md), [GNOME](results/2026-12-25-gnome.md), [one build for old distributions](results/2026-12-25-build.md). Not run yet: the graphics card tests (T24 to T28, real hardware) and Hyprland. The test IDs (T1, T2, ...) are the ones in the note's test plan.

Without anybody at the keyboard: `tests/kde.sh`, `tests/gnome.sh`, `tests/helper.sh` and `tests/selfinstall.sh` press the keys themselves (`ulp play`, a pretend user made with uinput) and read what a test window got (`ulp window`).

## Build (on Linux)

```sh
# Arch / CachyOS: sudo pacman -S --needed base-devel libxkbcommon
# Fedora:         sudo dnf install gcc libxkbcommon-devel
# Ubuntu/Debian:  sudo apt install build-essential libxkbcommon-dev
cd tools/linux-companion
cargo build --release
cp target/release/ulp ~/.local/bin/    # or run it from target/release
```

## Keyboard helper probes (any desktop, also X11 and text consoles)

They need the keyboards (`/dev/input/event*`) and `/dev/uinput`, so run them with `sudo` (the real helper would be a root service, see the note).

| Test | Command | Write down |
|---|---|---|
| T5 | `sudo ulp devices` | Which devices are keyboards and pointers |
| T6 | `sudo ulp hotkey --seconds 60` | Does CapsLock & Space fire, and does normal typing (including AltGr characters, key repeat, Ctrl+C) still work? Delay added per key (printed). Does the Caps Lock light still follow? Repeat under KDE, GNOME and Hyprland |
| T7 | `sudo ulp hotstring --layout us` (your layout: `--layout es`, `--layout de --variant nodeadkeys`, ...) then with `--grab` | btw / umd / ckm in a text editor, a browser, a terminal; the check mark of ckm is not on most layouts and should be reported as missing |
| T8 | `sudo ulp type "Hello, AltGr: @ € ñ, not on the layout: ✓"` | What arrives in the text field |

Escape hatch: Esc three times quits the grabbing probes, and they stop by themselves after `--seconds`. If a terminal ever stops receiving keys, switch to a text console (Ctrl+Alt+F3) and kill `ulp`: closing the device releases the grab.

## KDE Plasma probes (as your user, no sudo)

```sh
ulp kwin                 # T10: on-the-fly script: cursor, active window, window list, timing
ulp kwin --repeat 20     # T10: cost of loading a script for each question
ulp kwin --center        # T12: centre the active window (a doo)
ulp kwin --watch 20      # T11: window activations as they happen (switch windows)

# T13: the installed script (shortcut + pushed activations)
kpackagetool6 --type=KWin/Script -i kwin/umodo-probe      # -u to update, -r umodo-probe to remove
kwriteconfig6 --file kwinrc --group Plugins --key umodo-probeEnabled true
qdbus6 org.kde.KWin /KWin reconfigure
ulp listen --seconds 60  # switch windows; press Meta+Ctrl+U
ulp kwin-invoke --repeat 50   # Umodo asking without a key press: latency

# T14-T16: layer shell (also Hyprland, Sway, niri, COSMIC)
ulp overlay --x 200 --y 200                      # rectangle above all windows; keep typing in the app below
ulp overlay --x 200 --y 200 --keyboard exclusive # keys go to the overlay; Esc closes
ulp overlay --x 200 --y 200 --click-through      # clicks reach the window below
ulp overlay --fullscreen                         # where is the pointer, without moving it?
```

## GNOME probes (as your user)

Install the extension by hand (no extensions.gnome.org), then log out and in once:

```sh
gnome-extensions pack gnome/umodo-probe@umodo.app --force --out-dir /tmp
gnome-extensions install --force /tmp/umodo-probe@umodo.app.shell-extension.zip
gnome-extensions enable umodo-probe@umodo.app      # takes effect after logging in again
# after logging in: gnome-extensions info umodo-probe@umodo.app   (State: ACTIVE?)
```

| Test | Command | Write down |
|---|---|---|
| T18 | `gnome-extensions info umodo-probe@umodo.app` after re-login | ACTIVE without any review or website |
| T19 | `ulp gnome --repeat 100` | Round trip of GetPointer; focused window; window list |
| T20 | `ulp gnome --center` | The focused window moves to the centre |
| T21 | `ulp gnome-menu` | A picture appears at the pointer above everything; keys you type go to it (printed), not to the app; does the app's title bar stay active? Esc hides it and the app gets the keys again |
| T22 | `ulp gnome-type "plain, AltGr: @ €, not on the layout: ✓"` | Which characters arrive (Mutter reportedly can't type key symbols missing from the layout on Wayland) |
| T23 | `ulp gnome-watch --seconds 30` | Focus changes arrive as they happen |

Remove: `gnome-extensions uninstall umodo-probe@umodo.app`.

## Added while testing

| Command | What for |
|---|---|
| `ulp shot`, `ulp cast`, `ulp gnome-shot` | T32: the screen through KWin, the portal (still or stream) or the extension |
| `ulp gnome-paste <text>` | T22: any character on GNOME, through the clipboard |
| `ulp gnome-watch` | T23, T31: also says when something is copied |
| `sudo ulp nav` | Tab or CapsLock held and the wheel turned: zooming out into a stak or a canvas, while both keys keep their own job (replaced by `ulp dive`) |
| `sudo ulp dive --always` | The key left of 1, or Esc, held and the mouse dragged: jump and dive; Esc and the wheel: slide. `tests/dive.py` tries it, `results/2026-12-25-dive.md` has what came out |
| `ulp lock`, `ulp lock-watch` | Content that stays in place on the screen while its window is dragged; `--how cut` is the way that is exact |
| `skia-floor/` | T2: a small program with Skia, built inside older distributions |

## Related

- `tools/app-borrowing` now builds on Linux too (POSIX shared memory in `src/shm.rs`): run its tests there to compare with the Windows numbers (T30).
- The note lists the GPU and AI checks (T24-T29); they need no code from here.
