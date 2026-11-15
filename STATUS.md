# Umodo prototype: status and handoff

Updated 2026-11-15. Branch `prototype-flexible-ui` (from `rename-umodo`). Read this first when continuing.

## What this is

The Rust prototype of the Flexible UI section of `(N_UMOD)/Planning.md`, built in the stages of `(N_UMOD)/Research/Last analysis before start.md` (the user's edits in that note are decisions; anything not edited follows the note's recommendation).

Gate 1 = stages A to G on Windows. Then Gate 2 (hotkey hook, pop-up at the cursor, one doo, active window), Gate 3 (the same on Linux, KDE Plasma on Wayland suggested).

## State

| Stage | State |
|---|---|
| A. Model | Done and tested: `crates/umodo-layout` (tiling, tabs, panels, commands, rules, YAML, undo, geometry planner) |
| Shell basics | In progress: `crates/umodo-shell` has theme, keys and menu modules; `shell.rs` (drawing and input) is next |
| B. Hand-over check (app on its own thread giving triangles) | Not started |
| C. Tabs | Model done; drawing and input not started |
| D. Panels | Model and geometry done; drawing and input not started |
| E. Windows | Model done (`tab.move` to `new_window` / `window`, satellites); shell not started |
| F. Keyboard and menus | `config/keys.yaml` and the menu interface exist; not wired |
| G. Separate process | Not started |

## How to check

```
cargo test -p umodo-layout     # 12 tests, including 10,000 random commands
cargo build                    # whole workspace
```

Rust is at `C:\Users\Anon\.cargo\bin`; if `cargo` is not found in a session, prepend that folder to PATH.

## Layout of the code

- `config/apps.yaml`: the mock apps (stand-in for manifests). `config/theme.yaml`: every colour and size. `config/keys.yaml`: default keys as named actions.
- `crates/umodo-layout`: no drawing. `model.rs` (workspace data), `ops.rs` (commands such as `tile.split`, applied atomically), `check.rs` (rules), `plan.rs` (rectangles for everything the shell draws), `session.rs` (undo), `tiling.rs`, `tabs.rs`, `panels.rs`, `catalog.rs`.
- `crates/umodo-shell`: egui shell. Planned files: `shell.rs` (state, drawing, gestures to commands), `main.rs` (window, load and save), tests with `egui_kittest` that save screenshots.
- Still to add: `crates/umodo-sdk` (the hand-over contract: input events in, textured triangles out, for thread and process) and `crates/umodo-mock-app`.

## Decisions made while building (for the user to review)

- **Join merges tabs.** When an area absorbs its neighbour, the neighbour's tabs move into it; nothing is closed. "Join Right" means the left area grows to the right.
- **Internal level mirrors the app level.** A new or emptied internal area shows a picker (the list of the app's kinds of internal area), as a new app area shows the launcher. Areas of both levels are removed only by joining.
- **Edge panels of an internal area belong to the view (the internal tab)**, so switching the tab switches the panels.
- **Satellite frames** (internal tabs dragged to another window) close by themselves when their last view leaves.
- **Panel tabs** move only within the panels of the same app or view, and only left to right or top to bottom.
- **Rotated text**: read as "vertical tabs are rotated": the back of left and right panels, and the vertical tabs of top and bottom panels. Vertical app and internal tab bars use stacked tabs with level text.
- **Panel names** in Planning.md unified to `pnt` and `pnb`, as in the glossary. A backup of Planning.md from before the fixes is beside it.
- **Extra default keys** (in `config/keys.yaml`): Ctrl+W and Ctrl+Shift+W close, Ctrl+Tab switches, Alt+E/S/D/F move focus, Alt+V and Alt+B split, Alt+1 to 4 toggle panels, Ctrl+Alt+Z undoes a layout change.
- **YAML crate**: `serde_norway` (the maintained continuation of `serde_yaml`). `bincode` is avoided; `postcard` is planned for messages to a separate process.

## Next steps, in order

1. `crates/umodo-shell/src/shell.rs`: draw a `WindowPlan` (areas, bars, tabs, panels, sections, handles, icons, corner caps, focus outline, launcher and picker), turn gestures into commands (corner drag to split or join with the zone rule and 12 px hysteresis, border drag, tab click and close, handle click and drag, icons, menus), keys from `keys.yaml`, extra windows through egui viewports, save and load the workspace as YAML.
2. A kittest test that renders the starter layout to `target/shots/*.png` and drives a corner split; look at the pictures.
3. Stage B: `umodo-sdk` and `umodo-mock-app`, one app (`notes`, `host: thread`) drawn from triangles.
4. Tab drag and drop with the four zones, "Send to" windows, panel reel, keyboard pass.
5. Stage G: `tracker` (`host: process`) as a separate program; kill test.
