# Umodo Alpha: status and handoff

Read this first when continuing. The first prototype's status is in `tools/prototype/STATUS.md`.

## What is being built

Umodo's Alpha: the core with its core apps (Settings, Bridges, Plugins, Moapps, Themes, Launcher, Hotkeys, Menus, Doos, Triggers, Explorer, Omni, Idex), its main apps (Mindoo, Drawdoo, Tracker, Mofoods, Calendar, Training), six bridges and six automenus, on Windows and Linux; and Umobi, the same on Android. It has to compile for macOS and iOS too.

## How it is made

| Crate | What it is | State |
|---|---|---|
| `tmec` | The tiling mechanic, without drawing | done, 77 tests; `examples/demo` is the demo it comes from |
| `metalcore` | Default metal: theme, fonts, icons, controls, graphs, lanes, tables of settings; draws without a GPU too | done, 18 tests; `files.rs` draws metal that is described in files (`umodo_formats::types::metal`), without tests so far |
| `umodo-sdk` | What an app is (`App`, `Cx`, `Manifest`), on a thread or as a process | done |
| `umodo-shell` | Windows made of areas of any app, or of a single section of an area: tabs, tiling, panels, palette, cheat sheet, workspaces; `quiet::Quiet` uses them without a screen | works, 10 tests |
| `umodo-desktop` | Puts the shell's windows on the screen (winit, wgpu) | seen working on Windows and KDE |
| `bindcore` | What a key press means: contexts, sets of hotkeys, hotstrings | done, 9 tests |
| `umodo-explore` | Results of anything in sixteen views, with filters, trees and saved searches | done, 3 tests |
| `boxcore` | Boxes: text as it is edited (`flat.rs`), pages with all their commands and a way back (`page.rs`), Markdown there and back (`md.rs`, markore), which file a page becomes (`file.rs`), how blocks look at any scale (`draw.rs`), the caret, keys and mouse (`edit.rs`), a page of boxes (`pageview.rs`), colors of code (`code.rs`) | 14 tests of the parts before `draw.rs`; the drawing was written last and never looked at; spaces and the canvas come next |
| `umodo-core` | The core: main folder, settings, doos, hotkeys, menus, automenus, triggers, bridges with their companions (`assets/bridges`), clipboard, catalogue of packages (`packages.rs`), index of files (`index.rs`), work on files with a way back (`files.rs`) | works on Windows; the Linux side of `os/` is missing |
| `umodo-apps` | The core apps on threads of the core: Launcher, Settings, Hotkeys, Doos, Triggers, Menus, Moapps, Plugins, Themes, Bridges, Explorer, Omni | written and looked at in pictures, except Idex (`idex/`): a first version of its Page area with the panels Text, Outline and Page View, never run yet |
| `umodo` | The program: `umodo help` (open, run, menu, ask, quit; `--home --hidden --shy --for`), icon in the tray | seen working on Windows |
| `umodo-demo` | A main folder of a made-up person with everything in it (`files/`, `studio.rs` makes pictures, sound, films, documents) at a pinned time, `NOW` | made in 1.4 s; it grows with every app |
| `umodo-formats`, `seekore`, `umodex` | File formats, index of files, searches | done before the Alpha |
| `umodo-daemon` | Hooks, menu windows and Linux parts of the prototype; they move into `umodo-core` | to be taken apart |

Then: boxcore and Idex, trakore, the main apps in repositories of their own, Umobi, the test installation (the made-up world, its clock pinned by `Hello.now`, so it looks the same on any day).

## How to look at it

- **Any app in the made-up world, without a screen**: `cargo run -p umodo-apps --example apps -- <folder> "app/area;step;step"…` writes one picture per scene. Steps: `state={json}` (`{umodo}` is the main folder) `size=900x600` `light` `name=x` `click=Text` `over=` `right=` `double=` `hot=Ctrl+F` `write=` `at=x,y` `drag=x,y,x2,y2` `run=[app:]command {json}` `wait=ms` `texts`.
- Other pictures: `cargo run -p umodo-explore --example results -- <folder>`, `cargo run -p umodo-shell --example look -- <folder>`, `cargo run -p metalcore --example gallery -- <folder>`, `cargo run -p umodo-core --example menus -- <folder> [names]` (menus that ship with Umodo, and how long each took).
- **The real program**: `cargo run -p umodo-demo -- <folder>` makes the made-up world, `umodo --home <folder> --shy --for 60` runs in it, beside the screens and with F13 to F24 as its only keys, and ends by itself.
- A bridge alone: `cargo run -p umodo-core --example bridge -- <main folder> <bridge> [seconds] [doo {json}]…`; `node --test crates/umodo-core/tests/bridges.mjs` uses the companions of Obsidian, Premiere Pro and After Effects with a stand-in for the program.
- Tests: `cargo test -p <crate>`. `umodo-apps/tests/demo.rs` opens every area of every app in the made-up world and builds, moves and undoes things in it.

## Decisions made while building

- The icons in the corners of areas are all there only if the area is wide or has several tabs; otherwise the switcher and the eye.
- Keyboard focus follows the mouse unless a text field has the caret.
- Hotkeys inside windows are the commands of the apps' manifests; the core can change them. Hotkeys everywhere are bindcore's.
- A section can have an area for itself (`Area.part`). It is about the area of the same kind beside it, which then doesn't show it a second time.
- In a narrow area the panels at the sides stay closed until somebody opens them.
- Searching in a folder looks at everything below it; without a search the folder shows only what is right in it.
- Contexts can have a value after a slash: `blender:over/dopesheet`, `obsidian:vault/<name>`, `bridges:connected/<name>`, `plugins:on/<name>`, `moapps:installed/<name>`.
- Changing something that ships with Umodo (a menu, a hotkey, a doo) makes a copy of one's own; "Back to how it came" removes it.
- Premiere Pro and After Effects have their companion as a CEP extension, Photoshop and Excel are used through COM (a PowerShell script that stays open), Blender has a startup script, Obsidian a plugin.

## Known gaps

- Settings: "only on this device", its key in the file, earlier values, "works after a restart". Launcher: workspaces and Quit in the right-click menu. Doos: a warning when two have the same name.
- Explorer: contexts of its own (`explorer:item-type`, `explorer:view`, …), keys for views and previous searches, time presets, a grid of small previews for several selected things, "show the items too" in the folder tree.
- Omni: the toast that offers to link areas that fit each other.
- Menus: `grows`, `max` and `dim` are written by the editor but not drawn yet.
- The companions of Photoshop, Premiere Pro, After Effects and Obsidian were only tried with stand-ins, not inside the real programs.
