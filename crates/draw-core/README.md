# draw-core

Drawdoos as data, a core service of Umodo (Planning.md, "Services": drawcore). The minimum for any app to read and
write drawdoos programmatically:

- `model`: a drawdoo (`Doc`): its objects in layer order, their points, colours, pictures, parents, comments, and
  the counters that give out ids.
- `ops`: the log of changes (`Op`), how to record an app's own change (`record`), and the drawdoo as it was at a
  given time (`rewind`).
- `file`: the files of an idex (the snapshot `<name>.json`, the log `<name>.ops.jsonl`, `idex.json`): reading,
  writing, appending to the log.

No operating-system code and no drawing. How shapes are drawn and edited by hand (the curves, gestures, undo and
redo, looks, the descriptions for an AI reader) is Drawdoo's, the app in the
[Umodo-Drawdoo](https://github.com/BigHead-Himself/Umodo-Drawdoo) repository, which builds on this crate as any
other app can.

## Using it

```toml
[dependencies]
draw-core = { git = "https://github.com/BigHead-Himself/Umodo-Core", tag = "draw-core-v0.1.0" }
```

```rust
use draw_core::{file, model::{Kind, Object, Point}, ops};

let path = file::current(idex_folder).expect("a drawdoo");
let (mut doc, _log) = file::load(&path)?;
let before = doc.objects.clone();
let mut line = Object::new(doc.ids.object(), Kind::Line, now);
line.points = vec![Point::new(doc.ids.point(), 10.0, 10.0, 3.0, 0.0, now), Point::new(doc.ids.point(), 200.0, 10.0, 3.0, 0.0, now)];
doc.objects.push(line);
if let Some(op) = ops::record(&mut doc, &before, "added", "added a line", now) {
    file::append_log(&file::log_path(idex_folder, &doc.name), &[op])?;
    file::write(&path, &doc)?;
}
```

## Versions

- **The crate** follows semantic versioning, each release tagged `draw-core-v<version>` in Umodo-Core. While it is
  0.x, a change that can break an app raises the minor number (0.1 to 0.2); additions and fixes raise the last.
  Apps pin a tag and move to a new one when they are ready. Changes are listed in `CHANGELOG.md`.
- **The file format** is `file::FORMAT`, written in every snapshot (`format`). It goes up when the meaning of
  existing data changes (old data would read or draw differently), not when a field is added that older readers can
  skip. A reader refuses a snapshot in a newer format than it knows (update draw-core); a new draw-core reads every
  older format.
