# draw-core

Drawdoos as data, a core service of Umodo (Planning.md, "Services": drawcore). The minimum for any app to read and
write drawdoos programmatically:

- `model`: a drawdoo (`Doc`) while a program works with it: its objects in layer order, their points, colours,
  pictures, parents, comments, what they point at, and the counters that give out numbers.
- `ops`: the steps of its history (`Op`), how to note an app's own change (`record`), what can be undone (`stacks`),
  and the drawdoo as it was at a given time (`rewind`).
- `file`: the drawdoo in its files (`Open`): reading, saving, its history, the clipboard; and the space (the project folder)
  that it is in.
- `form`: how both fit together: ids, colours, points.

The files are Umodo's own formats, described in [`formats/draw.md`](../../formats/draw.md) and
[`formats/track.md`](../../formats/track.md), with schemas and examples beside them; the crate `umodo-formats` reads
and writes them. An AI or a script that only knows those pages can write a drawdoo without this crate.

| File | What it is |
|---|---|
| `<name>.draw` | The drawdoo as it is now (`draw/1`). |
| `<name>.draw.tcore` | Its history (`track/1`): one line per step, with who did it and only what is different. |
| `_space/id.json` | Which space the folder is, and the drawdoo that opens with it (`space/1`). |

No operating-system code and no drawing. How shapes are drawn and edited by hand (the curves, gestures, undo and
redo, looks, the descriptions for an AI reader) is Drawdoo's, the app in the
[Umodo-Drawdoo](https://github.com/BigHead-Himself/Umodo-Drawdoo) repository, which builds on this crate as any
other app can.

## Using it

```toml
[dependencies]
draw-core = { git = "https://github.com/BigHead-Himself/Umodo-Core", tag = "draw-core-v0.4.0" }
```

```rust
use draw_core::{file::{self, Open}, model::{Kind, Object, Point}, ops};

let path = file::current(space_folder).expect("a drawdoo");
let (mut open, mut doc) = Open::load(&path)?;
let before = doc.objects.clone();
let mut line = Object::new(doc.ids.object(), Kind::Line, now);
line.points = vec![Point::new(doc.ids.point(), 10.0, 10.0, 3.0, 0.0, now), Point::new(doc.ids.point(), 200.0, 10.0, 3.0, 0.0, now)];
doc.objects.push(line);
let step = ops::record(&mut doc, &before, "app:mine", "added", "added a line", now);
let saved = open.save(&path, &doc, step.as_slice(), |_| None)?;
if saved.joined {
    // Another program had changed the drawdoo meanwhile. Both changes are in it now.
    doc = open.doc(&doc.name);
}
```

What it takes care of:

- **Others who write the same drawdoo.** Nothing is locked. Whoever saves takes in what was changed meanwhile, object
  by object and setting by setting, and the steps of both are in the history in the order of their times. If somebody
  changed the file with a text editor, which leaves no steps, the next one who saves notes a step for it, so that it can be
  undone too.
- **What it doesn't know.** Keys of newer versions and of plugins, and objects that can't be read, stay in the file where
  they are, also when an object is deleted and brought back. A file of a newer version (`draw/2`) can be looked at and
  isn't written (`Open::only_look`).
- **Crashes.** Each file is written as a whole or not at all, the history first. If only that was written, the missing
  steps are done when the drawdoo is opened the next time.
- **Pictures** are kept by their path from the folder of the space, its id, and a fingerprint, so that they are found again
  when the drawdoo is moved.

In a program, objects and points have numbers, which hold for as long as the drawdoo is open (`Open::name` and
`Open::id` go between them and the ids in the file, like `k3f9x`).

## Versions

- **The crate** follows semantic versioning, each release tagged `draw-core-v<version>` in Umodo-Core. While it is
  0.x, a change that can break an app raises the minor number (0.1 to 0.2); additions and fixes raise the last.
  Apps pin a tag and move to a new one when they are ready. Changes are listed in `CHANGELOG.md`.
- **The file format** has a version of its own, in the first line of every file (`"umodo": "draw/1"`). It goes up when the
  meaning of existing data changes, not when a key is added that older readers can skip. See
  [`formats/README.md`](../../formats/README.md).
