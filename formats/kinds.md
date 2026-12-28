# What Umodo's programs note down

A [track](track.md) says with `kind` (in its first line) or `k` (in a line) what its records are. This page lists the kinds that Umodo's own programs write, and what the value `v` of each holds. A program of somebody else uses its own name before the dot, such as `mindoo.word`; what it doesn't list here is said by its `about`.

Where they lie: `tracks/<device>/<program>/<kind>/2026-12.jsonl`, one folder per device and one file per month (UTC). Only the device writes there, so nothing has to be joined when the folders are synced.

- `"shape": "state"`: each record says how something is from then on, until the next one. `"v": null` means that nobody knows, such as after the program has ended.
- `"shape": "event"` (the usual): something happened at that moment, or during `d`.

## Drawdoo

### `draw.op`

A step in the history of a drawdoo, `Timeline.draw.tcore`. It has no `v`; what was done stands in the keys for histories: `seq`, `by`, `did`, `note`, `changes`, `path`, `undoes`, `redoes`. `did` is one of: drew, extended, inserted, moved, deleted-points, deleted-segments, curvature, thickness, rotated, scaled, colour, layer, renamed, arrow, closed, joined, dissolved, simplified, pasted, aligned, copied-curvature, copied-thickness, copied-colour, targets (what an object points at was found out), took back and did again (undo and redo), changed (another program did it), found (what was there before the history began).

### `draw.view/1`

A state: what Drawdoo shows. A new record comes with every change.

```json
{"t":1798301013440043,"v":{"on":true,"shown":true,"folder":"C:/Drawdoos","idek":"idek-00001","drawdoo":"C:/Drawdoos/idek-00001/drawdoo-00001.draw","objects":3}}
```

| Key | Value | Meaning |
| --- | --- | --- |
| `on` | yes or no | It takes the mouse and the keys: somebody is drawing. |
| `shown` | yes or no | The drawdoo is on the screen. |
| `folder` | path | Where the spaces with drawdoos lie. |
| `idek` | text | The space that is open. Drawdoo still says it with the word from before. |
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

## Mindoo

What Mindoo records while somebody shows and says what an AI is to do. These tracks don't lie in `tracks/` but in the folder of the session, beside its [recodoo](recodoo.md) files and the recordings of the screen and the voice: `input.tcore`, `mouse.tcore` and so on. Places on the screen are pixels, counted from the upper left corner of the first monitor; areas are left, top, width, height. A key that has nothing to say is left out.

### `mindoo.input/1`

An event: the mouse and the keys (`input.tcore`). `event` says what it was:

```json
{"t":1798301013440043,"v":{"event":"button-down","button":"left","x":812,"y":440,"window":2098434,"title":"scene.blend - Blender","app":"blender.exe"}}
{"t":1798301013440043,"v":{"event":"element","x":812,"y":440,"element":{"name":"Fat","type":"Slider","area":[790,430,180,20]}}}
{"t":1798301015120340,"v":{"event":"key-down","key":"S","code":83,"with":["Ctrl"]}}
```

| `event` | Keys |
| --- | --- |
| `button-down`, `button-up` | `button` (left, right, middle, x1, x2), `x`, `y`. When it goes down also `window` (its number), its `title` and `app`; or `drawing` (yes: somebody draws with Drawdoo), or `sticky` (yes: it hit a picture of Drawdoo's that lies over the windows). |
| `element` | What is under a click, with the same `t` as the click: `x`, `y`, and `element` with its `name`, `type` ("Button"), `id`, `class`, `area`, and if it has no name, its `parent`. It comes later, since looking it up takes a moment. |
| `behind` | What a picture of Drawdoo's hid where the click was, with the same `t` as the click: `title`, `app`, `element`, and `cover`, the picture. |
| `wheel`, `wheel-sideways` | `turns` (notches; below 0 is down, or to the left), `x`, `y`. |
| `key-down`, `key-up` | `key` ([its name](README.md#hotkeys)), `code` (its number in Windows), `with` (Ctrl, Shift, Alt, Win, if they are down), `typed` (what it types), `again` (yes: it is held down). In a program whose keys aren't recorded, such as a password manager, only `hidden`: yes. |
| `pause`, `continue` | The recording was paused, and went on. |

### `mindoo.mouse/1`

A state: where the pointer is, `[x, y]` (`mouse.tcore`).

### `mindoo.windows/1`

An event: the windows (`windows.tcore`). Without `event`, another window is in front, or its title has changed: `window` (its number), `title`, `app`, `area`, and for another window `class` and `maximized`. With `"event":"moved"`: `window`, `area`, `maximized`. With `"event":"list"`: `windows`, all that are open, each with `title`, `app`, `area`, `minimized`.

### `mindoo.browser/1`, `mindoo.explorer/1`

States: what is open in the browser in front (`browser.tcore`: `window`, `app`, `title`, `url`), and in the File Explorer in front (`explorer.tcore`: `window`, `folder`, `selected`, which is a list of paths, `focused`, `tabs`, how many; `more`: how many more are selected than are listed).

### `mindoo.clipboard/1`

An event: something was copied (`clipboard.tcore`). `app`: which program did it. `formats`: in how many formats. Then `text`, or `files` (paths), or `image` (a picture in the session's folder) with its `size`. Of a long text, `text` has the beginning, `file` is where all of it is, and `chars` says how long it is.

### `mindoo.drawdoo/1`

A state: whether Drawdoo is `running`, `on` (it takes the mouse), `shown`; `peek` (it is hidden for a moment), `objects` (yes: something is drawn), `plain` (it draws without its artistic looks, for the recording), `covers` (yes: a picture hides windows), and `drawdoo`, the file. What it knows itself is in [`draw.view`](#drawview1).

### `mindoo.behind/1`

A state: what the pictures of Drawdoo's hide from the video (`behind.tcore`). `covers`: the pictures, each with `what` (snip, screen, picture), `name`, `area`; an empty list: nothing is hidden any more. `windows`: the windows behind them, each with `window`, `title`, `app`, `class`, `area`, `seen` (the areas that would show there), and `elements`: what is in them, from the outside in.

```json
{"type":"Button","name":"Send","id":"sendButton","depth":2,"area":[560,310,180,50]}
```

An element has `type`, `name`, and if there is something to say `value`, `text`, `id`, `on`, `selected`, `password` (yes: what is in it was not read), `depth` (how deep it lies in the window), `area`. `same`: yes: the window has what it had in the record before, so `elements` is left out. `quiet`: yes: nothing was read there, because it is a program whose keys aren't recorded. `cut`: yes: there was more. `ms`: how long it took to look.

### `mindoo.heard/1`, `mindoo.chunk/1`

The voice while it is being understood. `voice/chunks.tcore`, an event: a chat that listens has `began` or `ended` (`event`), its `chunk` (they take turns, from 1), `chat` and `account`. `voice/<chat>.tcore`, an event: how its text grew: of what stood there, `keep` that many characters, and `add` this after them. The last record has the whole text as `final`.

### `mindoo.word/1`, `mindoo.said/1`

What was said, with times. `words.tcore`, an event for each `word` that Whisper heard, with how long it lasted (`d`): `sure` (0 to 1), `phrase` (its number, from 1), `aligned` (yes: a second program found its time). `transcript.tcore`, an event for each sentence as it was understood: `text`, `chunk`, `timed`: "whisper", so the time is exact, or "live", when it first showed.

### `mindoo.frame/1`

An event: a screenshot out of the video (`frames.tcore`): `id`, `why` it was taken ("left click", "speech", "every 20 s"), `file`, and around the `pointer` also a `crop`.

### `mindoo.git/1`

A state: the repositories that are worked on (`git.tcore`): `repos`, each with `repo` ("owner/name"), `project`, `issues` (whether Mindoo files issues there: on, ask, off), `path`, `branch`, `head` (the commit), `dirty` (how many files are changed), `default` (its main branch).
