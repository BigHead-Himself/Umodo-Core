# What Umodo's programs note down

A [track](track.md) says with `kind` (in its first line) or `k` (in a line) what its records are. This page lists the kinds that Umodo's own programs write, and what the value `v` of each holds. A program of somebody else uses its own name before the dot, such as `mindoo.word`; what it doesn't list here is said by its `about`.

Where they lie: `tracks/<device>/<program>/<kind>/2026-12.jsonl`, one folder per device and one file per month (UTC). Only the device writes there, so nothing has to be joined when the folders are synced.

- `"shape": "state"`: each record says how something is from then on, until the next one. `"v": null` means that nobody knows, such as after the program has ended.
- `"shape": "event"` (the usual): something happened at that moment, or during `d`.

## Umodo itself

The core writes these as long as somebody's rule for the kind allows it ("What isn't tracked" in the settings).

### `app.focus/1`

A state: which program is in front. A new record comes when another window, title or document comes to the front; `"v": null` stands where nobody was there, or where tracking was paused.

```json
{"t":1793610410886032,"v":{"app":"Blender","program":"blender.exe","title":"lighthouse.blend","document":"C:/studio/Harbor Lights/3D/lighthouse.blend"}}
```

| Key | Value | Meaning |
| --- | --- | --- |
| `app` | text | The name of the program, as people say it. |
| `program` | text | The name of its file. |
| `title` | text | What the title bar says, without the name of the program. |
| `document` | path | The file that it shows, where a bridge or the program tells. |
| `site` | text | In a browser: the site, such as "example.org". |

### `device.active/1`

A state: `true` while somebody uses the device, `false` once nothing was touched for some minutes (the setting "Away after").

### `input.activity/1`

Samples, one for each minute in which something was touched: how many `keys` were pressed, how many `clicks` were made, how many `turns` the wheel made. Never which ones.

```json
{"t":1793610420000000,"d":60000000,"v":{"keys":112,"clicks":4,"turns":9}}
```

### `web.page/1`

A state: the page that is open in the browser, with its `site`, `title` and `address`. The extension for browsers writes it.

### `media.play/1`

A state: what is playing, with its `title`, `artist` and `album`. `null`: nothing.

### `body.weight/1`, `body.steps/1`, `body.heart-rate/1`

Samples with a number as their value: kilograms; steps in the time that the record lasts; beats per minute.

### `body.sleep/1`

A span from falling asleep to waking up. `v` can hold how much of it was `deep`, from 0 to 1.

## Tracker

### `tracker.project/1`

A span that somebody attributed by hand. What Tracker's rules find out isn't written down: they are tried again whenever they change.

```json
{"t":1793696520000000,"d":2520000000,"v":{"project":"Harbor Lights","task":"Edit","tags":["film"],"rating":4,"comment":"The horn comes earlier now."},"by":"user"}
```

`project` can be `""`: this time doesn't count. They don't lie over each other: Tracker cuts the one that was there before.

### `by-hand.<name>/1`

A lane that somebody fills in by hand, with its title, its icon and its shape in the first line of the file. `v` holds a `title`, and the infos that the lane asks for: `rating`, `comment`, `tags`.

## Mofoods

### `food.meal/1`

Something was eaten. What is in it stands in the record, so that it stays true when a food is changed later.

```json
{"t":1794981600000000,"v":{"name":"Breakfast","rows":[{"food":"0193f2a0-7c1e-7b3a-9d55-2f1e8c0a4b6d","title":"Rolled oats","amount":60,"unit":"g","in":{"energy":223,"protein":8.1}}]},"by":"user"}
```

`in` holds the nutrients of the row by their names, for that amount: energy in kcal, everything else in grams. A row can stand for a portion of a recipe: it has `"recipe"` instead of `"food"`, and `"unit":"portion"`.

Foods (`per-100`), recipes and goals use the same names. A nutrient that isn't there isn't known; that is something else than 0.

| | Names |
|---|---|
| Energy | `energy` |
| Protein, and what it is made of | `protein` `histidine` `isoleucine` `leucine` `lysine` `methionine` `phenylalanine` `threonine` `tryptophan` `valine` |
| Carbohydrates | `carb` `sugar` `starch` `fiber` |
| Lipids | `lipid` `saturated` `monounsaturated` `polyunsaturated` `omega-3` |
| Minerals | `salt` `calcium` `iron` `magnesium` `potassium` `zinc` `iodine` `selenium` |
| Vitamins | `vitamin-a` `vitamin-b1` `vitamin-b2` `vitamin-b6` `folate` `vitamin-b12` `vitamin-c` `vitamin-d` `vitamin-e` `vitamin-k` |

## Training

### `training.battery/1`

A span from the first set to the last, with the `routine` and the `regime` that it belongs to, the `body` weight in kg, and `notes`.

### `training.set/1`

A span: the time under tension of one set.

```json
{"t":1794937442120000,"d":38400000,"v":{"exercise":"Goblet squat","n":2,"reps":12,"weight":24,"target":{"reps":12,"weight":24,"pause":90},"guess":["d"]},"by":"user"}
```

| Key | Value | Meaning |
| --- | --- | --- |
| `exercise` | text | The title of the exercise. |
| `n` | whole number | Which set of the exercise it was, from 1. |
| `reps` | whole number | How many repetitions. |
| `weight` | number | In kg. |
| `side` | text | "left" or "right", for exercises that take turns. |
| `target` | whole | What was aimed at: `reps`, `weight`, and the `pause` after it, in seconds. |
| `guess` | list | What nobody measured, and Training guessed: `t` its beginning, `d` its length. |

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
