# core-drawing: draw-core as a core service (research, 2026-12-04)

Tests for the note `N-ALL\UMOD\Research\Draw-core as a core service - looks, themes, thin Drawdoo.md`. Workspace
member (shares `target\` with the Umodo crates). Branch `research-core-drawing-service` here (Umodo-Core) and in
Umodo-Drawdoo.

**The user asked (2026-12-04) to keep both worktrees after the research, in case this route is taken:**
`%TEMP%\worktrees\umodo-core-research-core-drawing-service` and
`%TEMP%\worktrees\umodo-drawdoo-research-core-drawing-service`. Commit and push the branches; do not remove the
worktrees.

## Status (handoff)

| Step | State |
|---|---|
| 1. draw-core looks: canonical shapes (`shape.rs`), flattening (`curve.rs`), meshes (`tess.rs`, `mesh.rs`), fill fields (`field.rs`) | Done: figures `results/looks.png`, `results/fill-models.png` |
| 2. Speed of tessellation (`cd-bench`) | Next |
| 3. Mock UI themed by draw-core (umodo-shell parts + `draw_core::theme`) | Not started |
| 4. Drawdoo's shapes as anchors + handles (Drawdoo worktree, real drawdoos copied); thin Drawdoo + draw-core service over a pipe | Not started |
| 5. Reliability (kill, freeze, restart, bad input, two writers, version skew) | Not started |
| 6. Hotkeys and menus in the core (decisions without asking an app; geometric contexts) | Not started |

## Build and run

```
cargo build --release -p core-drawing
target\release\cd-figures tools\core-drawing\results
```

## Layout

- `src/raster.rs`: a processor rasterizer for `draw_core::mesh::Mesh` (pixel centres, top-left rule,
  premultiplied colours blended over, bilinear textures), PNG output, 5x7 labels.
- `src/shapes.rs`: rounded rectangles (8 anchors, 4 straight sides), ellipses, smooth curves (Catmull-Rom handles),
  blobs, stars.
- `src/bin/cd-figures.rs`: the figures.
