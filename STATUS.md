# Umodo prototype: status and handoff

Updated 2026-11-15 (fourth session). Branch `prototype-flexible-ui` (from `rename-umodo`), pushed. Read this first when continuing; it is meant to make the earlier chat transcripts unnecessary.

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
| C. Tabs | Done and tested (`tests/tabs.rs`): click, close, middle-click, new, pin, badge hue, rows menu, wheel scroll, bar to another edge, "Send to"; drag and drop (reorder, to another bar, middle of an area, edge band to split, out of the window, onto a window box), Ctrl and Shift selection, Esc calls a drag off, the bar moves along to show the tab that came to the front. App tabs and internal tabs use the same code (`drag.rs`) |
| D. Panels | Done and tested (`tests/panels.rs`): handles (click, drag, Esc puts the size back), pushy and flying, back and reel tabs, sections collapse and reorder by dragging the header, panel tabs dragged between back and reel (also where a missing strip would be) and to the opposite edge (a band along that edge stands for a panel that is closed or not there), Ctrl and Shift selection of panel tabs, app handles push internal handles aside; the reel in rows (columns in top and bottom panels) that the wheel moves one at a time, with a divider dragged to show more or fewer rows (Esc puts them back); a crowded back scrolled smoothly by the wheel. To try: open the right panel of Hotkeys (seven tabs in its reel) or the bottom panel of Explorer (three) |
| E. Windows | Done and tested: a tab dragged out of the window gets a new window; boxes at the bottom of the window during a drag stand for a new window and for each other window; "Send to" in the tab menu (mouse and Alt+T); each window's size and place are kept in the workspace file (`window.place`) and used when it opens again; a layout across two windows survives the file (`random_ops.rs`) and is drawn again by a new shell (`tests/tabs.rs`). Tried in the real window (step 6): a tab dropped on "New Window" opens a second operating-system window with the app running in it; both windows come back at their place and size after a restart, also after the second one was moved and resized. **Not built:** dragging a tab onto another window directly (the boxes replace it) |
| F. Keyboard and menus | Done and tested (`tests/keyboard.rs`): keys from `config/keys.yaml` (focus, split, tabs, move a tab by direction, panels, full screen, undo); menus worked with the left hand (every item shows a left-hand key, Tab and Shift+Tab move the mark, Space chooses, Esc closes); menus opened by key: area (Alt+A: split, join, swap, wider, narrower, taller, shorter, tab bar), tab (Alt+T: close, pin, move, badge, send to a window), corner (Alt+Q), app switcher (Alt+G), each with Shift for the internal level; "Define Max Rows..." asks in a box; refused commands say why at the bottom left. **Not tried:** Alt+letter in the real window (Windows may beep) |
| Gate 2 (Windows) | Built and tested (`crates/umodo-daemon`, 13 tests): a global hotkey through the low-level keyboard hook (chords such as Ctrl+Alt+Space, and combinations such as CapsLock & Space where CapsLock pressed alone keeps its job); a menu at the pointer in a window that never takes the focus (drawn with Skia on the processor, see-through around its rounded corners and shadow); a doo run with an input and an output (any language: inputs as JSON on standard input and as environment variables, outputs as JSON or plain text); the active window read (title, class, process, program path). Measured: a key reaches the daemon's loop in 0.07 ms, the menu is drawn in 3.6 ms and is on screen 9.5 ms after the key, a Python doo takes 63 ms. The menu, its keys and its doos were also tried on the real screen by posted messages (`tools/daemon-try.ps1`): the focus stayed in the window that had it. **Not tried:** the hotkeys from a real keyboard |
| Gate 3 (Linux) | Not started: needs the Linux machine |

**Gate 1 (stages A to G) and Gate 2 are built and tested on Windows.** What is left needs the user.

## Waiting for the user

1. **Try the shell by hand** (`target\debug\umodo.exe`; `--fresh` starts from the starter layout): Alt+letter keys (Alt+A area menu, Alt+T tab menu, Alt+Q corner menu, Alt+G app switcher, Alt+E/S/D/F focus, Alt+V/B split, Alt+Z undo): do they work without a Windows beep? Hold F1 for tooltips. Drag tabs (also out of the window, and onto the boxes at the bottom), borders, panel handles, section headers, the reel's divider (open the right panel of Hotkeys: seven tabs in its reel; wheel over the reel and over the back). Type in Notes, also with an input method (IME) if you use one. Does dragging feel right; does a drag that leaves the window behave?
2. **Try the daemon by hand** (`target\debug\umodo-daemon.exe`): see step 9 below.
3. **One question seen in the real window**: in an area with one tab (no tab bar), the corner icons sit over the top corners of the app's content and cover what the app draws there (Notes' "Count" button). Recommendation: tell each view which corner rectangles are covered (a "safe area", as phones do around the camera), so an app can leave them free. The other choice: a thin strip for the corner icons whenever the tab bar is hidden.
4. **Review "Decisions made while building"** below; each one is a recommendation unless you made it.
5. **Gate 3** needs the Linux machine (KDE Plasma on Wayland is the analysis note's suggestion).

## How to check

```
cargo build --workspace        # also builds umodo-mock-app.exe, which the Tracker test needs
cargo test --workspace         # 51 tests; pictures land in target/shots/*.png (the daemon's tests flash a menu at 240,200 for a moment)
target\debug\umodo.exe         # the real window; --fresh ignores the saved layout; --no-focus opens it without taking the keyboard
pwsh tools\realwin.ps1 -Out target\shots\real\x -NoFocus -Steps "887,488,move;887,488,down;1122,235,drag;1122,235,up;0,0,shot"
target\debug\umodo-daemon.exe  # Gate 2: CapsLock & Space or Ctrl+Alt+Space anywhere opens the menu; --hotkey "Win+F2" for others; Q quits
pwsh tools\daemon-try.ps1      # starts the daemon, posts it what its hook would post, takes pictures of its menu
```

Rust is at `C:\Users\Anon\.cargo\bin`; in a Bash tool call use `export PATH="/c/Users/Anon/.cargo/bin:$PATH"`. `tools/realwin.ps1` opens the real window (with `-NoFocus` it does not take the keyboard), sends it mouse messages without moving the real mouse, moves and sizes the second window, lists the windows of the process and saves pictures of every Umodo window (step kinds are listed in the script). The layout is kept in `%APPDATA%\Umodo\prototype\workspace.yaml`. Keys have not been tried in the real window: posted key messages do not set the keyboard state that Alt and Ctrl are read from, so only a person at the keyboard can try them.

## Layout of the code

- `config/apps.yaml` (mock apps = stand-in for manifests; `host: placeholder | thread | process`, `program`, `args`), `config/theme.yaml` (every colour and size), `config/keys.yaml`.
- `crates/umodo-layout`: no drawing. `model.rs` (workspace data), `ops.rs` (commands such as `tile.split`, applied atomically), `check.rs` (rules), `plan.rs` (rectangles for everything the shell draws), `session.rs` (undo), `tiling.rs`, `tabs.rs`, `panels.rs`, `catalog.rs`.
- `crates/umodo-sdk`: what an app is built with. `protocol.rs` (the hand-over contract: `FrameIn` with views and input in, `FrameOut` with meshes and texture changes out; no egui types), `link.rs` (thread link over channels; process link over the program's standard input and output, length-prefixed postcard), `egui_app.rs` (an app implements `App::view(ui, view)`; one egui context per view; tessellated meshes go out as bytes).
- `crates/umodo-mock-app`: lib (`run(app_id, link)`) + program (`--app tracker`). Notes: document (button, checkbox, slider, text editor, "Fail", "Hang 5 s") and outline; Tracker: an animated timeline; panel sections.
- `crates/umodo-daemon` (Gate 2): `hotkey.rs` (key names, chords and combinations, `Matcher`: what the hook decides for each key event, no system code), `doo.rs` (the doo header, running a doo with inputs and reading its outputs), `draw.rs` (a menu drawn with Skia into a picture, item rectangles for the pointer; style in `config/menu-style.yaml`), `win.rs` (the keyboard and mouse hooks, the menu window, the active window, sending keys and text, the message loop), `main.rs` (the program to try). Tests: `tests/windows.rs` (sends keys with codes no keyboard has: vk97 to vk99), `tests/doos.rs` (doos in `tests/doos/`). The doos of the menu are in `doos/` at the top of the repo.
- `crates/umodo-shell`: `shell.rs` (Shell, `Cx` drawing context, drawing and gestures, named actions), `drag.rs` (tab selection and dragging, drop targets), `menus.rs` (what each menu holds; `MenuKind` names the menus that keys and items can open), `menu.rs` (the small menu interface: items, left-hand keys, the pop-up, the box that asks for a value), `host.rs` (starts apps, routes input to views, paints their meshes, notices an app that ended, restart on click, "not answering" badge), `theme.rs`, `keys.rs`, `main.rs`. Tests: `tests/shots.rs`, `tests/hosting.rs`, `tests/tabs.rs`, `tests/panels.rs`, `tests/keyboard.rs`, helpers in `tests/common/mod.rs` (`harness`, `harness_first_window`, `shot`, `wait_until`, `click`, `click_with`, `drag`, `drag_to`, `release`, `plan`, `tab_rect`, `find_app`).

## How the hand-over works (stage B and G)

- A view is one rectangle an app draws: the content of an internal area (id = internal tab id) or the body of a panel section (id = section id). Coordinates are local to the view.
- Each shell frame, `Hosts::view` (called while drawing) registers the rectangle with egui, collects the input meant for it (pointer if over it or pressed on it, keys if its internal area is focused and no menu is open) and paints the meshes last received. `Hosts::end` sends each app one `FrameIn` holding only the views that changed or have input. The app draws when it hears something or when its own animation timer fires, and sends a `FrameOut`; the link wakes the shell, which repaints.
- **Input and its answer in the same frame**: while drawing, `Hosts::view` keeps empty places for each view's triangles among the shell's shapes (`Painter::add(Shape::Noop)`), so they stay under whatever the shell draws later (corner icons, flying panels, menus). At the end of each window's frame `Hosts::end_window` sends each app its `FrameIn`, waits up to 4 ms (`Hosts::wait`) for the answers of apps that got input, and fills the places (`Painter::set`). An app that answers within 4 ms shows the answer in the frame of the input; a slower one in the next frame, as before. Notes answers a click in about 0.2 ms; tried in the real window too.
- The shell validates what it receives (texture sizes, index ranges, finite positions): bad data is dropped.
- Measured in the tests: Notes draws its view in about 0.2 ms; Tracker as a program sent 11 drawings in about 0.9 MB (first one carries the font texture).
- **Stress measurement** (`tests/stress.rs`, numbers in `target/shots/stress.txt`; mock apps "Stress (thread)" and "Stress (program)" in the launcher, kinds List and Canvas):

  | | On a thread | As a program (pipe) |
  |---|---|---|
  | List of 100,000 rows, scrolled: answer, within the frame | 0.3 ms | 0.6 ms |
  | List: per picture | about 200 to 300 kB of triangles | 199 kB through the pipe |
  | Canvas of 1,000 moving boxes: pictures a second | 33 | 35 |
  | Canvas: per picture | 3.2 MB of triangles | 3.1 MB through the pipe (about 100 MB a second) |
  | Canvas: the app draws one / the shell takes it over | 4.1 ms / 1.1 ms | 3.6 ms / 1.0 ms |

  So the pipe costs almost nothing next to the drawing itself, and a separate program is as quick as a thread here. The weight is in the triangles: about 3 kB per box with egui's smooth edges, and about 100 bytes per letter. If it ever matters: 16-bit indices where a mesh is small, shared memory instead of the pipe, or sending shapes instead of triangles (this would tie the contract to one toolkit). The canvas reaches 33 to 35 pictures a second, not 60, because the mock app waits 16 ms after each drawing before the next; the pipe is not the limit.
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
- **A dropped tab** joins the tabs of an area when dropped in its middle and splits the area when dropped in a band along an edge (30% of the smaller side, between 36 and 160 pixels; `drag:` in the theme). Dropped outside the window it gets a new window.
- **Boxes at the bottom of the window during a tab drag**: "New Window" and one per other window. They are the way to send a tab to another window without screen positions (Wayland), and the way to make a window when Umodo fills the screen.
- **Ctrl+click on a tab** starts a selection that includes the tab in front, as browsers do. A selection holds tabs of one kind (app tabs, internal tabs of one app, or panel tabs of one app or view).
- **Esc** calls off every drag; for a border or a panel handle it puts the size back.
- **A panel that receives a tab opens.** Dropping a panel tab on the body of a panel keeps the strip it was in.
- **Menu keys** are given automatically: a letter of the item's name where a left-hand one is free, otherwise the next free left-hand key. So the key of an item can change when the menu's content changes.
- **New default keys**: Alt+A, Alt+T, Alt+Q, Alt+G open the area, tab and corner menus and the app switcher; with Shift, the same for the internal level. "Alter App Instead" and "Alter Internal Instead" are the last item of the area and edge menus.
- **A key pressed in a window acts in that window**: if the focus was in another window it first moves to the window's first area.
- **The reel** shows one row at first and takes at most half of its panel. Its tabs share a row evenly (as many as fit at 84 points each; in a top or bottom panel a column holds as many as fit at that height). The wheel moves it one row at a time; the divider under it (beside it in a top or bottom panel) shows a row more or less for each row's height it is dragged, never fewer than one row.
- **A crowded back scrolls smoothly** with the wheel (a notch is 40 points); its first and last tab are cut off where the strip ends.
- **Scrolling makes no undo step**: neither the wheel over a tab bar nor over a panel strip. Changing how many rows a reel shows does.
- **A window's frame waits up to 4 ms for apps to answer its input**, so that the answer shows in the same frame. Apps that take longer show it a frame later and do not hold the shell up for more than that.
- **No area smaller than 120 points, no internal area smaller than 60** (`min_area`, `min_iare` in the theme): changes that would make one are refused or stop; a window made small by hand may still squeeze them.
- **Mock panels for trying the reel**: Hotkeys' right panel has seven tabs in its reel (four rows of two), Explorer's bottom panel three (three columns of one).
- **The daemon is a program of its own** (`umodo-daemon`), as the research notes plan: the keyboard hook, hotkeys, the doo runner and the menu overlay belong to the always-running backend, and the shell does not need them yet.
- **Hotkeys of the trial**: CapsLock & Space and Ctrl+Alt+Space both open the menu. CapsLock pressed alone still switches capitals, on release instead of on press, as AutoHotkey does with a prefix key.
- **The open menu takes its keys only**: the item letters, the arrows, Tab, Enter, Space and Esc never reach the app while it is open. Another key closes it and does its own job; Ctrl, Alt, Shift and Win pass without closing it; a click outside closes it.
- **After a chord with Alt or Win** the daemon sends the unused key vkE8, so that letting go of Alt does not open the app's menu bar and Win does not open Start (AutoHotkey's "menu mask").
- **Keys the daemon sends carry a mark**, so its own hook lets them pass. Keys sent by other programs fire no hotkeys, as in AutoHotkey.
- **The doo header**: a block of comment lines after a line `umodo doo`, YAML inside: `name`, and `inputs` and `outputs` as lists of fields (`name`, `type`: text, bool or number, `default`, `label`). Any comment marker works, so it is the same in every language.
- **Doo inputs and outputs**: inputs as one JSON object on standard input and as `UMODO_IN_<NAME>` environment variables; outputs as one JSON object on standard output, or, for a doo with one output, the text it prints. The program is chosen by the file's extension (`.py` python, `.ps1` pwsh, `.cmd` and `.bat` cmd, `.js` node, anything else runs itself); the trial ends a doo after 10 seconds.
- **Menus are drawn with Skia on the processor** into a see-through window, as the menu engine note recommends; their colours and sizes are in `config/menu-style.yaml`, apart from the shell's theme.
- **The doos of the trial live in `doos/`** at the top of the repo, until Settings names the folders to search.

## Steps taken (a record for whoever continues)

1. **Keys**: done in part. Internal tabs now switch with Ctrl+` and Ctrl+Shift+` (Ctrl+Alt+Tab belongs to Windows); undo, redo and new window are Alt+Z, Alt+Shift+Z, Alt+N (Ctrl+Alt+letter is AltGr on international layouts); reset is in the corner menu only. Alt+Shift+E/S/D/F moves the active app tab to the area in that direction, or splits when there is none (test `tests/keyboard.rs`).
2. **Tab drag and drop** (stage C): done. `drag.rs` finds the target under the pointer (a bar: insertion index and marker line; the middle of an area: add as a tab; a band along an edge: split; outside the window: new window; the boxes at the bottom: new window or another window) and rehearses the command on a copy of the workspace, so the model decides what is allowed and gives the reason shown beside the pointer. Gesture state lives in `Gestures` (in `shell.rs`).
3. **Panels** (stage D): done. `Panel` has `reel_rows`, `reel_scroll` and `back_scroll`, set by the command `panel.strips`; `plan_panel` lays the reel out in rows or columns and gives the divider (`reel_divider`) and the numbers the shell needs (`reel_total`, `reel_visible`, `reel_scroll`, `reel_per_line`, `back_scroll`, `back_max_scroll`). The shell clips a scrolled back to its strip (`Ui::set_clip_rect`), which also clips where the tabs take the pointer.
4. **Keyboard menus** (stage F): done. `Menu::new` gives the items their keys; `menu::keys` takes the keys of an open menu before anything else reads them; an item can open another menu (`Act::Menu(MenuKind)`) or a box that asks for a value (`Act::Ask`). An item whose command the model would refuse is shown greyed (the command is rehearsed on a copy of the workspace).
5. **Windows** (stage E): done. `Window` has `pos` and `size`; the shell notes them each frame from the viewport (`window.place`, no undo step) and opens windows with them.
6. **Try the real window**: done with `tools/realwin.ps1` (pictures in `target/shots/real/`). What was seen:
   - `--no-focus` works: the window opens at 1400 by 860 without taking the keyboard. The 16 by 16 window of the earlier try was winit's hidden helper window ("Winit Thread Event Target"), which .NET picks as the main window of the process; a close message sent to the real window ends the program at once (code 0) and saves the layout.
   - The real window has no margin: the shell fills it. The margin of 8 is only the test harness's.
   - Mouse messages: the Notes tab dragged into the middle of the Explorer area joins its tabs and Notes draws there; dropped on "New Window" it opens a second real window ("Umodo 2", 1000 by 680) with Notes running in it; two clicks on "Count" give 2 and the "Size" slider drags to 2.0, so input reaches the hosted app.
   - `workspace.yaml` keeps each window's place and size; the second window, moved and resized from outside, came back there after a restart.
   - **Seen, not decided:** in an area with one tab (no tab bar) the corner icons sit over the top corners of the app's content: in window 2 the "N" icon covers Notes' "Count" button. Recommendation: tell each view which corner rectangles are covered (a "safe area", as phones do around the camera), so an app can leave them free; the other choice is a thin strip for the corner icons whenever the tab bar is hidden.
   - **Only a person can try:** Alt+letter keys without a system beep, F1 tooltips, the feel of dragging, the pointer leaving the window during a drag, text input and IME in Notes, a display scaled above 100% (this PC's is at 100%).
7. **Room for every area**: done. `plan::too_small` compares the plans before and after a change; the shell refuses a change that would make an area smaller than `min_area` (120 points) or an internal area smaller than `min_iare` (60) and says why at the bottom left; menu items that would do it are greyed, and a tab drop that would do it is refused beside the pointer. A border dragged too far stops where there is still room (the step is halved until it fits); a panel handle stops too. Areas that were already that small (a small window) or hidden are let be. Test: `tests/keyboard.rs` (picture 25). **Accessibility names**: done. Every part a person can act on has a role and a name (`Cx::name`, and `Cx::help` names a button by its F1 text): tabs and panel tabs by their title, section headers by theirs, borders "Border between areas" or "Border between internal areas", the reel's divider, icons and handles by their F1 text, menu items by their label. The tests run with `with_accessibility_check(true)`, and `tests/shots.rs` and `tests/keyboard.rs` call `check_accessibility` and find parts by name (`kittest::Queryable::query_by_label`).
8. **Stress view and same-frame answers**: done (see "How the hand-over works").
9. **Gate 2 on Windows**: done (see the table). To try by hand: run `target\debug\umodo-daemon.exe`, then in Notepad (or anywhere) press CapsLock & Space or Ctrl+Alt+Space: the menu opens at the pointer and the caret stays in Notepad; S types today's date into Notepad, A shows the window's title in capitals (a doo), D what was read about the window, Esc closes, Q quits. Also try: CapsLock alone still switches capitals; letting go of Alt after Ctrl+Alt+Space does not open Notepad's menu bar. **Known limit:** while a program run as administrator is active, the hook sees no keys and nothing can be typed into it, unless the daemon also runs as administrator (later: "UIAccess", which needs a signed program installed under Program Files). AutoHotkey has the same limit.
10. **Gate 3** needs the Linux machine (KDE Plasma on Wayland suggested in the analysis note): the hook, the menu window and the active window have to be written again for it (`win.rs` has a Linux twin to come); `hotkey.rs`, `doo.rs` and `draw.rs` carry over.

## Notes for whoever continues

- **Writing files from the Bash tool**: a heredoc whose text contains single quotes (Rust `'a`, `'#'`, apostrophes) can fail with "unexpected EOF while looking for matching quote". Use the Write tool for Rust files, and for patches write a small Python file with the Write tool and run it.
- **egui 0.37** (sources in `~/.cargo/registry/src/index.crates.io-*/egui-0.37.0`): `eframe::App` has `ui(&mut self, ui, frame)`; `Id::unique(..)` replaces `Id::new`; `RawInput` has no `modifiers` (send `Event::ModifiersChanged`); `TexturesDelta.set` holds a list of deltas per texture and must be `.clear()`ed before it is dropped; `ImageData` has only `Color`; `WidgetInfo::labeled(Role::Button, ..)`; `show_viewport_immediate(id, builder, |ui, class| ..)`; colours from hue use `HsvaGamma`; raw wheel input is `Event::MouseWheel` in `i.events`.
- **egui_kittest 0.37**: `Harness::builder().with_size(..).with_accessibility_check(true).wgpu().build_ui_state(|ui, shell| shell.ui(ui), shell)`; `step()` draws one frame per queued event; `run()` loops until nothing asks for a repaint and panics after 4 steps, so use `step()` while an animated app is on screen; a missing glyph panics (draw arrows as shapes, not as text); `render()` gives an image to save. The default font has no "▾".
- **Tests run one by one** (`.cargo/config.toml` sets `RUST_TEST_THREADS=1`): with eight drawing tests at once the test program crashed once with an access violation, probably in the graphics driver. One by one it ran clean eight times in a row.
- **The test harness leaves a margin of 8 around what it draws**, so tests ask the shell where a window was drawn (`Shell::window_rect`, used by `plan()` in `tests/common`). The real window has no margin.
- **Esc ends a drag inside egui** (`drag_stopped()` is true on that frame). Use `Cx::dropped(&resp)` to act only when the button was let go.
- A cold start of a session costs a lot of the usage window. Read this file, then only the files the next step touches (`shell.rs` is the big one).

Persist handoff of the third session: `C:/Users/Anon/claude-persist/handoffs/2026-11-15_124008_a6a8232a.md` (it points back to this file).
