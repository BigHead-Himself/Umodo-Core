# draw-core changes

## 0.6.0 (2027-01-01)

Everything that a drawdoo looks like is here now, so that Umodo's core draws it the same way wherever it is seen.

- New: `look::Art` with its two looks, `glitch` and `scribble`, which were Drawdoo's; `paint::object_in` draws an object in one of
  them, and `paint::dots` the dots on the ground below.
- `place::Place` instead of `paint::Place`, without egui: its `to`, `pos`, `back`, `rect` and `fit` are plain numbers.
  `paint::rect` gives the rectangle on the screen.

## 0.4.0 (2026-12-28)

What was called an idek is a space now, in the files too: `_space/id.json` (`space/1`) instead of `_idek/id.json`
(`idek/1`), and links to pictures say `space-id` instead of `idek`. Folders and drawdoos from before are read, and an
`_idek` folder stays where it is.

- `file::space_file`, `space_of`, `read_space` and `write_space` instead of `idek_file`, `idek_of`, `read_idek` and
  `write_idek`; they take and return `umodo_formats::types::own::Space`. It isn't `model::Space`, which says what the
  coordinates of a drawing are on.
- A version before 0.4.0 doesn't see the spaces that this one makes. Apps that share a folder move to it together.

## 0.3.0 (2026-12-26)

Drawdoos have the file formats that all of Umodo uses (`draw/1`, `track/1`, `idek/1`; see the folder `formats`). Files of
older versions are not read.

- `<name>.draw` and `<name>.draw.tcore` instead of `<name>.json` and `<name>.ops.jsonl`; `_idek/id.json` instead of
  `idex.json`. `file::Open` reads and writes all of them: `load`, `save`, `ops`, `at`, `text_of`, `read_text`. `rename`,
  `drawdoos`, `current`, `read_idek`, `write_idek` and `idek_of` are functions of `file`.
- A step of the history holds only what is different, so a history is a small part of what it was.
- Several programs can have a drawdoo open and change it; `Saved::joined` says when to take it anew.
- `Op::by`: who did it. `Op::back`: the step backwards. `ops::stacks`: what can be undone and done again. `Op::order` is only
  there if the order isn't what follows from the changes. `record` takes who did it.
- `Object::points_at`: what an object points at is a part of it, no longer a "targets" step with data.
- `Point::hidden`: its marks don't show, and nothing selects it. Steps called "hid" and "showed" are no edits: undo passes
  them over.
- `Object::sticky` only: `is_sticky`, `set_sticky` and `Picture::pinned` are gone.
- `Doc::on_disk` instead of `Doc::number`, and no `Doc::format`. `Doc::name` is the name of its file. `Space::on` instead of
  `Space::kind`.
- The model has no `serde` any more: what is written is `umodo_formats::types::draw`.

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
