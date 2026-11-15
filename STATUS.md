# Umodo prototype: status and handoff

Updated 2026-11-15 (second session). Branch `prototype-flexible-ui` (from `rename-umodo`), pushed. Read this first when continuing; it is meant to make the earlier chat transcripts unnecessary.

## What this is

The Rust prototype of the Flexible UI section of `(N_UMOD)/Planning.md`, built in the stages of `(N_UMOD)/Research/Last analysis before start.md` (the user's edits in that note are decisions; anything not edited follows the note's recommendation). The user's request: "Proceed with the Umodo prototype now. Go as far as you can before requiring my manual input."

Gate 1 = stages A to G on Windows. Then Gate 2 (one global hotkey through the keyboard hook, a pop-up at the cursor in a window that doesn't take focus, one doo run with an input and an output, reading the active window), then Gate 3 (the same on Linux, KDE Plasma on Wayland suggested).

## State

| Stage | State |
|---|---|
| A. Model | Done and tested: `crates/umodo-layout` |
| Shell basics | Done: the shell draws a window from its plan and turns gestures into commands (`shell.rs`). Seen in `target/shots/01-starter.png` |
| B. Hand-over (app on its own thread gives triangles) | Done and tested: Notes (`host: thread`) draws and takes clicks inside a tile; a panic in the app leaves the shell running |
| G. Separate process | Done and tested: Tracker (`host: process`) is the program `umodo-mock-app`; killing it leaves its last picture and the shell running; a click starts it again |
| C. Tabs | Click, close, middle-click, new, pin, badge hue, rows menu, wheel scroll, bar to another edge, "Send to" in the right-click menu work. **Missing: drag and drop** (reorder, to another bar, drop on a zone to split, drag out to a new window) and Ctrl/Shift multi-selection |
| D. Panels | Handles (click, drag), pushy and flying, back tabs, sections collapse, panel menu work. **Missing:** section reorder by dragging the header, panel-tab drag between back and reel or to the opposite panel, reel rows with stepped scroll, "aepn handles push iepn handles away" |
| E. Windows | `tab.move` to a new or another window works from the tab menu; extra windows are egui viewports. **Missing:** drag outward, drop targets for other windows during a drag, saving window sizes, a test of two windows surviving a restart |
| F. Keyboard and menus | Keys from `config/keys.yaml` are wired (focus, split, tabs, panels, full screen, undo). **Missing:** menus usable by keyboard (accelerator keys), key-opened area, tab, corner and switcher menus, move a tab by direction, replace the Ctrl+Alt bindings (see below), errors shown on screen |
| Gate 2, Gate 3 | Not started |

## How to check

```
cargo build --workspace        # also builds umodo-mock-app.exe, which the Tracker test needs
cargo test --workspace         # 18 tests; pictures land in target/shots/*.png
target\debug\umodo.exe         # the real window; --fresh ignores the saved layout
```

Rust is at `C:\Users\Anon\.cargo\bin`; in a Bash tool call use `export PATH="/c/Users/Anon/.cargo/bin:$PATH"`. The real window has not been opened yet by an agent (only the windowless tests); nothing about real mouse and keyboard has been tried by hand.

## Layout of the code

- `config/apps.yaml` (mock apps = stand-in for manifests; `host: placeholder | thread | process`, `program`, `args`), `config/theme.yaml` (every colour and size), `config/keys.yaml`.
- `crates/umodo-layout`: no drawing. `model.rs` (workspace data), `ops.rs` (commands such as `tile.split`, applied atomically), `check.rs` (rules), `plan.rs` (rectangles for everything the shell draws), `session.rs` (undo), `tiling.rs`, `tabs.rs`, `panels.rs`, `catalog.rs`.
- `crates/umodo-sdk`: what an app is built with. `protocol.rs` (the hand-over contract: `FrameIn` with views and input in, `FrameOut` with meshes and texture changes out; no egui types), `link.rs` (thread link over channels; process link over the program's standard input and output, length-prefixed postcard), `egui_app.rs` (an app implements `App::view(ui, view)`; one egui context per view; tessellated meshes go out as bytes).
- `crates/umodo-mock-app`: lib (`run(app_id, link)`) + program (`--app tracker`). Notes: document (button, checkbox, slider, text editor, "Fail", "Hang 5 s") and outline; Tracker: an animated timeline; panel sections.
- `crates/umodo-shell`: `shell.rs` (Shell, `Cx` drawing context, all drawing and gestures, menus), `host.rs` (starts apps, routes input to views, paints their meshes, notices an app that ended, restart on click, "not answering" badge), `menu.rs` (the small menu interface; egui pop-up for now), `theme.rs`, `keys.rs`, `main.rs`. Tests: `tests/shots.rs`, `tests/hosting.rs`, helpers in `tests/common/mod.rs` (`harness`, `shot`, `wait_until`, `click`).

## How the hand-over works (stage B and G)

- A view is one rectangle an app draws: the content of an internal area (id = internal tab id) or the body of a panel section (id = section id). Coordinates are local to the view.
- Each shell frame, `Hosts::view` (called while drawing) registers the rectangle with egui, collects the input meant for it (pointer if over it or pressed on it, keys if its internal area is focused and no menu is open) and paints the meshes last received. `Hosts::end` sends each app one `FrameIn` holding only the views that changed or have input. The app draws when it hears something or when its own animation timer fires, and sends a `FrameOut`; the link wakes the shell, which repaints.
- So input reaches the picture one shell frame later. Planned improvement (not built): read `ctx.read_response(id)` for each view before drawing, send first, wait up to about 4 ms for the answer of apps that got input, then draw.
- The shell validates what it receives (texture sizes, index ranges, finite positions): bad data is dropped.
- Measured in the tests: Notes draws its view in about 0.2 ms; Tracker as a program sent 11 drawings in about 0.9 MB (first one carries the font texture).
- Known gaps of the contract: pop-ups cannot leave their view, no IME, no drag and drop between views, no shared GPU textures, key names are egui's, the process link copies bytes through a pipe (shared memory later).

## Decisions made while building (for the user to review)

- **Join merges tabs.** When an area absorbs its neighbour, the neighbour's tabs move into it; nothing is closed. "Join Right" means the left area grows to the right.
- **Internal level mirrors the app level.** A new or emptied internal area shows a picker (the app's kinds of internal area), as a new app area shows the launcher. Areas of both levels are removed only by joining.
- **Edge panels of an internal area belong to the view (the internal tab)**, so switching the tab switches the panels.
- **Satellite frames** (internal tabs sent to another window) close by themselves when their last view leaves.
- **Panel tabs** move only within the panels of the same app or view, and only left to right or top to bottom.
- **Rotated text** reads upward, as in Blender (`vertical_text: up` in the theme; `down` is the other choice). Rotated: the back of left and right panels, the reel of top and bottom panels.
- **A top panel that reaches the top of its area** starts after the corner icons, so the icons stay free.
- **Brightness in the theme is perceptual** (tab values 0.27 / 0.37 / 0.50); internal borders are tinted purple (`igap`).
- **Panel names** in Planning.md unified to `pnt` and `pnb`. A backup of Planning.md from before the text fixes is beside it.
- **Extra default keys** (in `config/keys.yaml`): Ctrl+W and Ctrl+Shift+W close, Ctrl+Tab switches, Alt+E/S/D/F move focus, Alt+V and Alt+B split, Alt+1 to 4 toggle panels, Alt+Z undoes a layout change, Alt+N opens a window, Ctrl+` switches internal tabs.
- **Apps are hosted through stdin and stdout** for the process case, one egui context per view, built-in (thread) apps are compiled into the shell.
- **YAML crate**: `serde_norway`. Messages to a process: `postcard`.

## Next steps, in order

1. **Keys**: done in part. Internal tabs now switch with Ctrl+` and Ctrl+Shift+` (Ctrl+Alt+Tab belongs to Windows); undo, redo and new window are Alt+Z, Alt+Shift+Z, Alt+N (Ctrl+Alt+letter is AltGr on international layouts); reset is in the corner menu only. Alt+Shift+E/S/D/F moves the active app tab to the area in that direction, or splits when there is none (test `tests/keyboard.rs`).
2. **Tab drag and drop** (stage C). Design: `Sense::click_and_drag()` on tabs; drag state in the Shell; drop target found from the plan under the pointer: a bar (insertion index, marker line), the middle of an area (add as a tab), one of four edge zones (`Rect::nearest_edge`, command `TabMove` with `TabTarget::Split`), outside the window (`TabTarget::NewWindow`), or a strip of boxes at the bottom listing the other windows (`TabTarget::Window`). Feedback on a top layer (`ctx.layer_painter` with `Order::Tooltip`). Ctrl-click toggles a selection, Shift-click selects a range; a drag moves the selection. Internal tabs: the same, limited to internal areas of the same app. Test with kittest: `drag_at` on a tab, `hover_at` over a zone, release, then check the workspace.
3. **Panels** (stage D): section reorder (`SectionMove`), panel-tab drag to a strip (`TabTarget::Panel`, also where a missing reel or back would be, and the opposite edge), reel rows with stepped scroll and a draggable divider (model needs `reel_rows`, `reel_scroll`, `back_scroll` on `Panel`), handles of app panels pushing internal ones aside (in `plan.rs`).
4. **Keyboard menus** (stage F): `MenuItem` gets an accelerator key (left-hand keys, assigned automatically); `menu::show` handles the key, Tab and Space to move and choose, Esc to close. Named actions `menu.area` (Alt+A: splits, join and swap by direction, resize steps), `menu.tab` (Alt+T), `menu.corner` (Alt+Q), `switcher.app` (Alt+G), `switcher.internal` (Alt+Shift+G). (`Shell::last_error` is now shown at the bottom left until the next command succeeds.) "Define Max Rows" should become an input box.
5. **Windows** (stage E): save size (and position where the system gives it) of each window in the workspace file; a test that a two-window layout survives YAML; closing an extra window runs `window.close`.
6. **Try the real window**: `target\debug\umodo.exe --fresh`. Things only a real run shows: Alt+letter keys without a system beep, F1 tooltips, extra windows, the pointer leaving the window during a drag, text input and IME in Notes.
7. Refuse splits and stop resizes that would make an area smaller than `min_area` / `min_iare`; accessibility names for the shell's parts (`Response::widget_info`), then turn `with_accessibility_check` on in the tests.
8. The send-first-then-wait improvement of the hand-over; a stress view (100,000-row list, 1,000-box canvas) hosted both ways, to measure the cost of the hand-over.
9. Gate 2 on Windows, then ask the user for the Linux machine (Gate 3).

## Notes for whoever continues

- **Writing files from the Bash tool**: a heredoc whose text contains single quotes (Rust `'a`, `'#'`, apostrophes) can fail with "unexpected EOF while looking for matching quote". Use the Write tool for Rust files, and for patches write a small Python file with the Write tool and run it.
- **egui 0.37** (sources in `~/.cargo/registry/src/index.crates.io-*/egui-0.37.0`): `eframe::App` has `ui(&mut self, ui, frame)`; `Id::unique(..)` replaces `Id::new`; `RawInput` has no `modifiers` (send `Event::ModifiersChanged`); `TexturesDelta.set` holds a list of deltas per texture and must be `.clear()`ed before it is dropped; `ImageData` has only `Color`; `WidgetInfo::labeled(Role::Button, ..)`; `show_viewport_immediate(id, builder, |ui, class| ..)`; colours from hue use `HsvaGamma`; raw wheel input is `Event::MouseWheel` in `i.events`.
- **egui_kittest 0.37**: `Harness::builder().with_size(..).with_accessibility_check(false).wgpu().build_ui_state(|ui, shell| shell.ui(ui), shell)`; `step()` draws one frame per queued event; `run()` loops until nothing asks for a repaint and panics after 4 steps, so use `step()` while an animated app is on screen; a missing glyph panics (draw arrows as shapes, not as text); `render()` gives an image to save. The default font has no "▾".
- A cold start of a session costs a lot of the usage window. Read this file, then only the files the next step touches (`shell.rs` is the big one).

Persist handoff of the second session: `C:/Users/Anon/claude-persist/handoffs/2026-11-15_093607_fb94b902.md` (it points back to this file).
