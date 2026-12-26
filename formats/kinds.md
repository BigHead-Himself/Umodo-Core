# What Umodo's programs note down

A [track](track.md) says with `kind` (in its first line) or `k` (in a line) what its records are. This page lists the kinds that Umodo's own programs write, and what the value `v` of each holds. A program of somebody else uses its own name before the dot, such as `mindoo.word`; what it doesn't list here is said by its `about`.

Where they lie: `tracks/<device>/<program>/<kind>/2026-12.jsonl`, one folder per device and one file per month (UTC). Only the device writes there, so nothing has to be joined when the folders are synced.

- `"shape": "state"`: each record says how something is from then on, until the next one. `"v": null` means that nobody knows, such as after the program has ended.
- `"shape": "event"` (the usual): something happened at that moment, or during `d`.

## Drawdoo

### `draw.op`

A step in the history of a drawdoo, `Timeline.draw.tcore`. It has no `v`; what was done stands in the keys for histories: `seq`, `by`, `did`, `note`, `changes`, `path`, `undoes`, `redoes`. `did` is one of: drew, extended, inserted, moved, deleted-points, deleted-segments, curvature, thickness, rotated, scaled, colour, layer, renamed, arrow, closed, joined, pasted, aligned, copied-curvature, copied-thickness, copied-colour, targets (what an object points at was found out), changed (another program did it), found (what was there before the history began).

### `draw.view/1`

A state: what Drawdoo shows. A new record comes with every change.

```json
{"t":1798301013440043,"v":{"on":true,"shown":true,"folder":"C:/Drawdoos","idek":"idek-00001","drawdoo":"C:/Drawdoos/idek-00001/drawdoo-00001.draw","objects":3}}
```

| Key | Value | Meaning |
| --- | --- | --- |
| `on` | yes or no | It takes the mouse and the keys: somebody is drawing. |
| `shown` | yes or no | The drawdoo is on the screen. |
| `folder` | path | Where the ideks with drawdoos lie. |
| `idek` | text | The idek that is open. |
| `drawdoo` | path | The drawdoo that is open. Missing: it is new, and nothing was drawn yet. |
| `objects` | whole number | How many objects it has. |
| `only-pins` | yes or no | Only its sticky objects are shown. |
| `names` | yes or no | The names of the objects are shown. |
| `look` | text | An artistic look: "glitch", "scribbles". |
| `recorded` | yes or no | A recording of the screen is under way. |
| `covers` | list | The pictures that hide something of the programs behind them, each with `object`, `name`, `what` (snip, screen, picture), `area` (left, top, width, height on the screen) and `file`. |

### `draw.selection/1`

A state: which points are selected, and which one is active, so that "this line" can be understood later. Points are counted from 0.

```json
{"t":1798301013412532,"v":{"drawdoo":"C:/Drawdoos/idek-00001/drawdoo-00001.draw","active":{"object":"oleq6","name":"rectangle-3","point":2,"points":4},"selected":[{"object":"oleq6","name":"rectangle-3","selected":4,"points":4}]}}
```
