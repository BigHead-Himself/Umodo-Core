# draw-core changes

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
