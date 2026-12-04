# app-borrowing: what one Umodo app can borrow from another

Research tests of 2026-12-03 for the note `N-ALL\UMOD\Research\Borrowing between apps - five angles tested in Rust.md`.
Standalone crate (not a workspace member); it uses `umodo-sdk`'s contract types by path and, since 2026-12-03,
`drawdoo-edit` from the Umodo-Drawdoo repository (then `drawdoo-core` by path; Drawdoo's data is draw-core's now).

## The five angles and the scenario for each

| Run | Angle | What happens |
|---|---|---|
| `ab-run s1` | 1. buttons, panel tabs, menus | A plugin in Python (`plugin/rename_plugin.py`) that only describes and answers commands as JSON lines; cold start, round trip, a plugin that hangs while frames go on |
| `ab-run s2` | 2. borrowing an internal area | Notes (thread) borrows Explorer's Contents area (program); Notes locks its address and hides its view switcher; Explorer's `selection` output is linked to Notes' editor; keys Explorer did not declare go to Notes; Explorer killed and restarted from its saved state |
| `ab-run s3` | 3. showing without editing | Ideator (thread) boxes embed Notes' `notes.render` views (program), zoomed from 0.5 to 2 and back; glyph atlas per view or per app; exact, quantized or frozen scale; a note changed on disk; Notes killed (Ideator's fallback) and restarted |
| `ab-run s4` | 4. showing and editing through borrowed parts | Curator's video views embedded in two Ideator boxes, its timeline lent as an area and its effects as a panel section, both linked to the canvas's active box; scrubbing, effects, entering a box, Esc going up, Curator killed and restarted |
| `ab-run s5` | 5. optional functionality | Drawdoo's see-through layer over the canvas, a recorder subscribed to its `stroke` port by kind; Drawdoo killed (Ideator draws the strokes from their file), restarted, and never installed |
| `ab-video` | 3, 4 | Video frames from another program: pipe vs shared memory, and the upload to the graphics card, 472x270 to 3840x2160 |
| `ab-drawdoo` | 5 | The user's real drawdoo files read and turned into masks with `drawdoo-core`, no Drawdoo running; `old-reader/` and `compare_bounds.py` compare two versions of the crate on the same files |

Results: `results/*.md` and the pictures `results/*.png` (drawn by `src/raster.rs` from what the headless shell put together).

## Build and run

```
set CARGO_TARGET_DIR=%TEMP%\worktrees\ab-target   (any folder outside the vault)
cargo build --release
target\release\ab-run all        (or s1 ... s5; about a minute)
target\release\ab-video
target\release\ab-drawdoo --dump new.json [--mask-png mask.png]
```

`ab-run` copies `N-ALL\UMOD\Research\*.md` to `%TEMP%\ab-notes` and only ever changes the copies.

## Layout

- `src/proto.rs`: a sketch of version 2 of the hand-over contract: version 1 (`umodo-sdk`) plus parameters, typed ports, embeds, `live`, `embeds_live`, declared keys, saved state.
- `src/link.rs`: thread and program links (length-prefixed postcard, as in `umodo-sdk`).
- `src/runner.rs`: the app side for egui apps. An embed is a `PaintCallback` shape in the host's painter, so its z-order is where the host paints it.
- `src/shell.rs`: a headless shell: places views, creates embedded views, keeps links (pickwhips), routes the pointer by geometry and keys by declaration, notices ended apps, restarts them with their saved state, composes the final triangles.
- `src/apps/`: stand-ins for Explorer, Notes, Ideator, Curator and Drawdoo.
- `src/raster.rs`: a small processor rasterizer for the pictures.
- `src/shm.rs`: named shared memory on Windows.

## Learned while building (worth keeping)

- **egui 0.37 has no fonts unless `default_fonts` is on** (`default = []`). The prototype's mock apps get them only because eframe enables the feature in the same workspace build; an app built on its own against `umodo-sdk` draws every glyph as a box. The SDK should enable `egui/default_fonts` itself.
- **A host must handle input before it paints** the embeds of a frame, or the first frame after a double-click still declares the box not live.
- **One egui context per view means one glyph atlas per view**: nine boxes of the same app rasterized and sent the same glyphs nine times (s3). One atlas per app, a quantized scale, or a scale frozen during the zoom gesture cut the atlas traffic by 10 to 100 times.
- **Links need types**: a canvas's `active` item may be a note; a timeline that takes compositions must ignore it (the shell should filter by the input's declared kind).
- **A file format can change meaning without changing its number**: drawdoo files are `format: 1` before and after points on the curve; both versions of `drawdoo-core` read all files without an error, and draw 78 of 180 older objects more than 10 px differently (results/drawdoo.md).
