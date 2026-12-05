# core-drawing: draw-core as a core service (research, 2026-12-04/05)

Tests for the note `N-ALL\UMOD\Research\Draw-core as a core service - looks, themes, thin Drawdoo.md`. Workspace
member (shares `target\` with the Umodo crates). Branch `research-core-drawing-service` here (Umodo-Core) and in
Umodo-Drawdoo.

**The user asked (2026-12-04) to keep both worktrees after the research, in case this route is taken:**
`%TEMP%\worktrees\umodo-core-research-core-drawing-service` and
`%TEMP%\worktrees\umodo-drawdoo-research-core-drawing-service`. The branches are committed and pushed; do not
remove the worktrees.

## Status

All steps done (see the note for the results):

| Step | Where |
|---|---|
| Canonical shapes and their looks as meshes | `crates/draw-core/src/{shape,curve,tess,mesh,field}.rs`; `cd-figures` |
| Speed of draw-core | `cd-bench` -> `results/bench-tess.md` |
| A theme made of drawdoos | `crates/draw-core/src/theme.rs`; `cd-theme` -> `results/theme.json`, `theme-parts.png`; the Flexible UI themed: `crates/umodo-shell/src/skin.rs`, `crates/umodo-shell/tests/skin.rs` (`UMODO_SKIN=<theme.json>` for the real shell) |
| Drawdoo's shapes as anchors + handles | Umodo-Drawdoo: `crates/drawdoo-edit/src/canon.rs`, `examples/canon_check.rs`; `drawdoo --render-doc`, `cd-compare` |
| draw-core service, thin Drawdoo | `crates/draw-core/src/service.rs`; Umodo-Drawdoo: `crates/drawdoo-thin`; `cd-core` -> `results/core-service.md` |
| Reliability (random and worst-case shapes, versions) | `cd-robust` -> `results/robust.md` |
| Hotkeys, menus, contexts | `cd-hook` -> `results/hook.md` |
| Painting on the processor | `drawdoo --bench-paint` -> `results/paint.md` |

Not done: the core owning a real see-through overlay window (GPU or layered window) for drawdoos; group opacity
(see-through objects drawn as one layer); an arrow cap or several paths per shape; the thin Drawdoo run as
WebAssembly (it compiles for `wasm32-wasip2`, 1.3 MB, but running it needs Wasmtime, not installed).

## Build and run

```
cargo build --release -p core-drawing
target\release\cd-figures tools\core-drawing\results
target\release\cd-bench
target\release\cd-theme tools\core-drawing\results
target\release\cd-robust
cargo test -p umodo-shell --test skin -- --nocapture
:: with the Umodo-Drawdoo worktree built (cargo build --release -p drawdoo -p drawdoo-thin;
:: cargo run --release -p drawdoo-edit --example canon_check -- <drawdoos copies> <canonical folder>):
target\release\cd-compare <drawdoo.exe> <drawdoos copies> <canonical folder> tools\core-drawing\results
target\release\cd-core <drawdoo-thin.exe> <canonical folder> tools\core-drawing\results
target\release\cd-hook <drawdoo-thin.exe> <canonical folder> tools\core-drawing\results
```

`cd-hook` installs a real low-level keyboard hook for a few seconds; it acts only on key events it sends itself
(marked in dwExtraInfo, virtual-key codes 0x97 to 0x99 that no keyboard has) and passes every other event at once.
Always work on copies of drawdoos (the user's are in `O:\Mindoos\Drawdoos`).

## Layout

- `src/raster.rs`: a processor rasterizer for `draw_core::mesh::Mesh` (pixel centres, top-left rule,
  premultiplied colours blended over, bilinear textures), PNG output, 5x7 labels.
- `src/shapes.rs`: rounded rectangles (8 anchors, 4 straight sides; `rrect4` per-corner radii), ellipses, smooth
  curves (Catmull-Rom handles), blobs, stars.
- `src/bin/`: `cd-figures`, `cd-bench`, `cd-theme`, `cd-compare`, `cd-core`, `cd-robust`, `cd-hook`.
