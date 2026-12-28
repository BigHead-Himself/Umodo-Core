# Umodo Alpha: status and handoff

Read this first when continuing. The first prototype's status is in `tools/prototype/STATUS.md`.

## What is being built

Umodo's Alpha: the core with its core apps (Settings, Bridges, Plugins, Moapps, Themes, Launcher, Hotkeys, Menus, Doos, Triggers, Explorer, Omni, Idex), its main apps (Mindoo, Drawdoo, Tracker, Mofoods, Calendar, Training), six bridges and six automenus, on Windows and Linux; and Umobi, the same on Android. It has to compile for macOS and iOS too.

## How it is made

| Crate | What it is | State |
|---|---|---|
| `tmec` | The tiling mechanic, without drawing | done, 77 tests; `examples/demo` is the demo it comes from |
| `metalcore` | Default metal: theme, fonts, icons, controls, graphs, lanes, tables of settings; draws without a GPU too | done; `files.rs` draws metal that is described in files (`umodo_formats::types::metal`), without tests so far |
| `umodo-sdk` | What an app is (`App`, `Cx`, `Manifest`), on a thread or as a process | done |
| `umodo-shell` | Windows made of areas of any app: tabs, tiling, panels, palette, cheat sheet, workspaces; `quiet::Quiet` uses them without a screen | first version, 10 tests |
| `umodo-desktop` | Puts the shell's windows on the screen (winit, wgpu) | seen working on Windows and KDE |
| `bindcore` | What a key press means: contexts, sets of hotkeys, hotstrings | done, 9 tests |
| `umodo-explore` | Results of anything in sixteen views, with filters, trees and saved searches | done, 3 tests |
| `umodo-core` | The core: main folder, settings, doos, hotkeys, menus, automenus, triggers, bridges, clipboard | written, hardly tested; menus of all four types looked at in pictures; `os/win.rs` (hooks, menu windows, icons, clipboard) compiles but has never run; Linux, the bridges' companions and most assets are missing |
| `umodo-apps` | The core apps | Launcher and Settings compile, not looked at yet; the others are next |
| `umodo` | The program | next |
| `umodo-formats`, `seekore`, `umodex` | File formats, index of files, searches | done before the Alpha |
| `umodo-daemon` | Hooks, menu windows and Linux parts of the prototype; they move into `umodo-core` | to be taken apart |

Then: boxcore and Idex, trakore, the main apps in repositories of their own, Umobi, the test installation with a space of made-up data (its clock is pinned by `Hello.now`, so it looks the same on any day).

## How to look at it

- Pictures without a screen: `cargo run -p umodo-explore --example results -- <folder>`, `cargo run -p umodo-shell --example look -- <folder>`, `cargo run -p metalcore --example gallery -- <folder>`.
- Menus: `cargo run -p umodo-core --example menus -- <folder> [names]` draws the menus that ship with Umodo and says how long each took.
- A real window: `cargo run -p umodo-desktop --example trees`.
- Tests: `cargo test -p <crate>`.

## Decisions made while building

- The icons in the corners of areas are all there only if the area is wide or has several tabs; otherwise the switcher and the eye.
- Keyboard focus follows the mouse unless a text field has the caret.
- Hotkeys inside windows are the commands of the apps' manifests; the core can change them. Hotkeys everywhere are bindcore's.
