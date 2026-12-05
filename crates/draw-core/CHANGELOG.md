# draw-core changes

## Research, branch research-core-drawing-service (2026-12-04/05, not released)

draw-core as a core service that draws, for Drawdoo and for UI themes (note `N-ALL\UMOD\Research\Draw-core as
a core service - looks, themes, thin Drawdoo.md`, tests in `tools/core-drawing`):

- `shape`: canonical shapes: anchors on the curve with explicit handles, a width per anchor, looks per point
  (curve and fill colours with intensities, glow, inner and outer bevels, tube, feathering) interpolated along the
  curve, the shape's own looks and picture, `ext` per app; `validate` against `Limits`; every field optional in
  JSON.
- `curve`: flattening with each sample's edge and place along it; distances, inside, mean value coordinates.
- `tess` and `mesh`: the looks as triangles with a colour per corner (the hand-over contract's mesh), lyon for
  fills, a work budget per shape; `field`: computed textures for fills whose colour varies inside.
- `theme`: parts drawn once and stretched (corners kept), states by rules, tints, the 8-anchor button rule.
- `service`: drawings kept, previews, commits (written by a thread of their own), meshes cached per shape, ids made
  unique per app, a JSON wire format.

## 0.2.0 (2026-12-03)

- `Object::parent_here` and `Object::lock_aspect`: "Parent new objects here" and the aspect-ratio padlock for
  every object, not only pictures (pictures keep theirs in `Picture`). Absent (false) in older files.
- `Picture::pinned`: a picture pinned over the screen (Drawdoo's snip mode, LWin+RButton). Absent (false) in
  older files.
- `Object::sticky` (2026-12-04, before 0.2.0 was tagged): any object can be sticky, usable while the app is
  otherwise off (Drawdoo's snips are pictures with it on). `Object::is_sticky` also counts `Picture::pinned`
  (files written before); `Object::set_sticky` clears it, so it is no longer written.

## 0.1.0 (2026-12-03)

First version, split out of Drawdoo's `drawdoo-core` when Drawdoo moved to its own repository (Umodo-Drawdoo):

- `model`: the data of a drawdoo, as Drawdoo writes it (file format 1). `Point::new` replaces Drawdoo's
  `Point::at`; `Handles` (pinned handles) is data here, its geometry stays in Drawdoo.
- `ops`: `Op`, `Change`, `diff`, `rewind`, `targets_until`, and `record` for an app's own change. The undo and
  redo stacks (`History`) stay in Drawdoo.
- `file`: snapshots, logs and `idex.json` (`read`, `load`, `write`, `write_json`, `append_log`, `drawdoos`,
  `current`, `read_idex`, `write_idex`), `FORMAT` = 1.
