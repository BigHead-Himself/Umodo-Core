# Doo (`doo/1`)

What the code file beside it takes, gives and is good for, so that it can be used as a node, in menus, as an effect and with hotkeys.

- Files: `code.py.udoo`
- Used by: Doos
- Kind: one JSON object
- JSON Schema: [schema](schemas/doo-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`resize.py.udoo`](examples/resize.py.udoo)

```json
{
  "umodo": "doo/1",
  "title": "Resize",
  "about": "Makes pictures smaller or larger. The proportions stay.",
  "icon": "image",
  "good-for": ["node", "menu", "hotkey"],
  "inputs": [
    {
      "input": "files",
      "type": "file",
      "many": true,
      "needed": true,
      "files": ["png", "jpg", "webp"],
      "from": "{selection}"
    },
    {
      "input": "width",
      "title": "Width",
      "type": "number",
      "default": 1200,
      "min": 16,
      "max": 16384,
      "step": 1,
      "unit": "px"
    },
    {
      "input": "format",
      "type": "choice",
      "default": "same",
      "choices": ["same", "png", {"choice": "webp", "title": "WebP (small)"}]
    }
  ],
  "outputs": [
    {
      "output": "made",
      "type": "file",
      "many": true,
      "about": "The new files, in the order of the old ones."
    }
  ],
  "runs": {
    "command": ["python", "{doo}"],
    "talks": "json",
    "stays": true,
    "needs": ["python>=3.11", "pillow"]
  },
  "metal": {
    "stacked": [
      {"holds": "files"},
      {"row": [{"holds": "width"}, {"holds": "format"}], "sizes": "fit"},
      {"button": "Resize", "does": "run"}
    ]
  },
  "asks": ["files:write"],
  "examples": [{"with": {"files": ["a.png"], "width": 100}, "gives": {"made": ["a-100.png"]}}]
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `good-for` | list of [GoodFor](#goodfor) | What it is good for. Umodo offers it there. |
| `inputs` | list of [Input](#input) | What it takes. |
| `outputs` | list of [Output](#output) | What it gives. |
| `runs` | [Runs](#runs) | How it is started, if not in the usual way for a file of its kind. |
| `metal` | [TilesOfPart](#tilesofpart) | How its controls lie: {"holds": "width"} is the control of the input called "width". Without it, there is one per row. |
| `asks` | list of text | What it wants to be allowed to do. The user is asked once. |
| `systems` | list of text | "windows", "linux", "macos", "android", "ios", if it doesn't run everywhere. |
| `when` | list of [Context](#context) | Contexts that it only makes sense in. |
| `examples` | list of [Example](#example) | Examples, for people and AIs, that Umodo also tests it with. |

### GoodFor

- `node`: A node: it has inputs and outputs that can be wired. Its tag is nodoo.
- `menu`: A menu item: it has controls. Its tag is menoo.
- `effect`: An effect: it changes data, mostly pictures and video. Its tag is fexdoo.
- `hotkey`: A hotkey: it needs nothing that somebody has to type in first. Its tag is hotdoo.

### Input

Something that a doo takes or gives, or a setting. The values that it can have, and how its control looks.

| Key | Value | Meaning |
| --- | --- | --- |
| `input` (needed) | text | Its name, as the code knows it. |
| `title` | text | What people see. |
| `about` | text | What it is for, for people and AIs. |
| `type` | [Kind](#kind) | "text" if left out. |
| `many` | yes or no | Several values. |
| `needed` | yes or no | It must have a value. |
| `default` | any | Its value at first. |
| `from` | text | Where its value comes from if nobody gives it one: "{selection}", "{clipboard}", "{folder}", "=…". |
| `min` | number |  |
| `max` | number |  |
| `step` | number | It goes in steps of this size. |
| `unit` | text | The unit of a number: "px", "EUR". |
| `choices` | list of [Choice](#choice) | The only values that it can have. |
| `files` | list of text | For files: which ones, like ["png", "jpg"]. "folder" stands for folders. |
| `control` | text | The control that shows it, where another one than usual is meant: "dial", "radio", "padlock". |
| `lines` | whole number | For a text of several lines: how many of them are in sight. |

### Kind

What kind of values a key has.

- `text`
- `number`
- `yes-no`
- `file`
- `item`
- `json`
- `time`: A point or a stretch of time, as exact as it is known: 2026, 2026-07-15, 2026-07-15T10:30Z.
- `duration`: How long: 1h30m, 4d.
- `size`: Bytes, shown as KB, MB, GB.
- `color`
- `choice`: One of the words in `choices`.

### Choice

One of several things to choose from.

One of: text, number, object.

| Key | Value | Meaning |
| --- | --- | --- |
| `choice` (needed) | any | The value. |
| `title` | text | What people see. |
| `icon` | text |  |
| `tip` | text |  |

### Output

Something that a doo gives.

| Key | Value | Meaning |
| --- | --- | --- |
| `output` (needed) | text | Its name, as the code knows it. |
| `title` | text | What people see. |
| `about` | text | What it is for, for people and AIs. |
| `type` | [Kind](#kind) | "text" if left out. |
| `many` | yes or no | Several values. |
| `needed` | yes or no | It must have a value. |
| `default` | any | Its value at first. |
| `from` | text | Where its value comes from if nobody gives it one: "{selection}", "{clipboard}", "{folder}", "=…". |
| `min` | number |  |
| `max` | number |  |
| `step` | number | It goes in steps of this size. |
| `unit` | text | The unit of a number: "px", "EUR". |
| `choices` | list of [Choice](#choice) | The only values that it can have. |
| `files` | list of text | For files: which ones, like ["png", "jpg"]. "folder" stands for folders. |
| `control` | text | The control that shows it, where another one than usual is meant: "dial", "radio", "padlock". |
| `lines` | whole number | For a text of several lines: how many of them are in sight. |

### Runs

How a doo is started and spoken to.

| Key | Value | Meaning |
| --- | --- | --- |
| `command` | list of text | The program and what is passed to it: ["python", "{doo}", "--width", "{width}"]. {doo} is the code file, and other names in { } are inputs. |
| `talks` | [Talks](#talks) | How it gets its inputs and gives its outputs. |
| `stays` | yes or no | It keeps running, and gets a line for each call. |
| `within` | [Duration](#duration) | The longest that it may take. |
| `in` | text | The folder that it starts in: "{folder}" is that of the first file it is given. |
| `needs` | list of text | What must be installed: ["python>=3.11", "pillow"]. |
| `on` | names with list of text | Other programs for some systems. |

### Talks

- `json`: One JSON object with the inputs on its standard input, one with the outputs on its standard output.
- `args`: The inputs are in its command, and what it prints is its only output.
- `nothing`: Nothing goes in or out.

### Duration

How long: "250ms", "1.5s", "1h30m", "4d".

### TilesOfPart

How panes and slots lie. {"row": […]} and {"column": […]} are panes, and only have slots in them. {"beside": […]} and {"stacked": […]} hold panes. Anything else is a slot, which has a pane to itself here.

One of: [RowOfPart](#rowofpart), [ColumnOfPart](#columnofpart), [BesideOfPart](#besideofpart), [StackedOfPart](#stackedofpart), [Part](#part).

### RowOfPart

A pane whose slots are next to each other. They are as wide as each other, unless something else is said.

| Key | Value | Meaning |
| --- | --- | --- |
| `row` (needed) | list of [Part](#part) | Its slots, from left to right. |
| `widths` | list of number | The share of the width that each gets, like [0.6, 0.4]. Only if the user set them. |
| `sizes` | [Sizes](#sizes) | "fit": each slot is as wide as what is in it. |
| `narrow` | [Narrow](#narrow) | What it does when there isn't enough room. |
| `id` | text | A name, so that other parts of the file can speak of it. |
| `title` | text | A header above it. |
| `icon` | text | The icon in the header. |
| `fold` | [Fold](#fold) | Whether it can be folded away, and how it is at first. Without it, it can't. |
| `look` | list of [PaneLook](#panelook) | What is drawn below or around its slots, from the outside in. |
| `each` | yes or no | The look goes around each slot rather than around all of them. |
| `tint` | number | A hue from 0 to 360 that tints it. The theme decides how strongly. |

### Part

What a slot holds: one control, a text, a picture. The first key says which, and its value is what it shows or is set to: {"slider": 0.5, "name": "zoom", "min": 0, "max": 1}. {} is an empty slot.

| Key | Value | Meaning |
| --- | --- | --- |
| `button` | text | Runs what `does` says. Its value is the text on it. |
| `plus` | text | A button that adds something, or shows the remaining options. |
| `menu-button` | text | A button that opens the menu in `menu`. |
| `ask-ai` | text | A button that opens a field to ask an AI for something. `about` tells the AI what it is for. |
| `delete` | text | A button with an X that removes something. |
| `checkbox` | yes or no | A box with a mark in it when it is on. |
| `switch` | yes or no | A switch. |
| `toggle` | yes or no | A button that stays down. `choices` can hold its text when off and when on. |
| `padlock` | yes or no | A padlock: true is locked. |
| `eye` | yes or no | An eye: true is visible. |
| `dropdown` | any | A list that opens to choose from `choices`. |
| `radio` | any | All `choices` are in sight, with a circle before each. |
| `buttons` | any | All `choices` are in sight, as buttons of which one is lit. |
| `cycle` | any | A button that goes to the next of `choices` with each click. |
| `calendar` | text | A date, chosen from a calendar. |
| `slider` | number | A slider from `min` to `max`. With `step` it goes in steps. |
| `dial` | number | A knob from `min` to `max`. |
| `number` | number | A field for a number. With `step` 1 it takes whole numbers only. |
| `field` | text | A field for text. `lines` makes it higher than one line. |
| `color` | text | A color, chosen in a color picker. |
| `color-box` | text | The color square itself, without a button to open it. |
| `hotkey-field` | text | A hotkey, chosen by pressing it. |
| `label` | text | Only text, an icon, or both. |
| `picture` | text | A picture file. |
| `video` | text | A video file. |
| `progress` | number | A bar from 0 to 1, or a circle with `round`. |
| `sound` | text | The loudness of a sound that is playing or being recorded. |
| `graph` | list | A tiny graph of numbers, drawn as `as` says: line, bars, pie, heat. |
| `tabs` | object | Tabs: each key is the title of a tab, its value what lies in it. |
| `list` | any | Many alike: a list of values, or the name of what gives them. `as` says how they lie: row, column, grid, table, cards, tiles, bricks, kanban, tree. |
| `divider` | yes or no | A thin line between slots. true if the user can drag it. |
| `gap` | any | Empty space: "stretch" takes all that is left, a number is so many characters wide. |
| `holds` | text | The control for something that the file declares elsewhere, by its name: an input or an output of a doo, an info. |
| `doo` | text | The controls of a doo, by its name or path. `shows` says which of them, `with` sets the others. |
| `auto` | text | In a menu: what the automenu of this name finds grows here. |
| `category` | text | In a menu: the name of a group of items, which takes a slot of its own. |
| `name` | text | The name by which its value is known to the doo or plugin behind it, and to wires. |
| `title` | text | The text beside it. |
| `icon` | text | The icon beside it, or on it. |
| `tip` | text | The tooltip. |
| `about` | text | What an AI should know about it. |
| `min` | number | The smallest value. |
| `max` | number | The largest value. For an automenu, the most slots that it may take. |
| `step` | number | The value goes in steps of this size. |
| `unit` | text | Shown behind the number: "px", "%". |
| `choices` | list of [Choice](#choice) | What there is to choose from: texts, or {"choice": "png", "title": "PNG"}. "-" is a line between them. |
| `faint` | text | Shown faintly while there is no value. |
| `lines` | whole number | How many lines high a field is. For an automenu, how many rows, steps, rays or rings of it are in sight at once; more are scrolled. |
| `as` | text | How it is shown. A graph: "bars" or "pie". A button: "tile", with a large icon above its text. A category: "middle", with its name in the middle. |
| `arrows` | [Arrows](#arrows) | Little arrows beside it, to go up and down. |
| `big` | yes or no | A larger, round button with only an icon. |
| `round` | yes or no | Drawn around a circle instead of along a line. |
| `far` | yes or no | In a radial menu, if it is the outermost of its band: the whole screen in its direction is its target. |
| `tint` | [Color](#color) | Its color, where it has one of its own. |
| `does` | [Does](#does) | What runs when it is clicked, or when its value changes. |
| `keys` | list of [Hotkey](#hotkey) | More hotkeys that hold while the mouse is over it, like {"hotkey": "Ctrl+LMouse", "does": "umodo:select"}. Those of a category hold over each of the items that come after it. |
| `menu` | [Menulet](#menulet) | The menu that it opens: a file, or what lies in it. |
| `from` | text | Where its value comes from: another part ("zoom"), an info ("rating"), or a formula ("=width / 2"). |
| `only-if` | text | It is only there while this formula is true. |
| `shows` | list of text | Which of a doo's inputs and outputs are shown, or which categories of an automenu, in this order. |
| `with` | object | Values for the inputs of a doo that aren't shown. |
| `inside` | [TilesOfPart](#tilesofpart) | What lies in it, for a button that is a region of its own. |
| `badge` | text | The category it belongs to, shown as a badge. |
| `grows` | [Side](#side) | For an automenu: where the next slots go, "right", "left", "up" or "down". Without it, where there is room. In a radial menu, whatever it says, it fills all of its group: step below step, ray beside ray, ring after ring. Without it, it stays in its band there. |
| `category-first` | yes or no | For an automenu: its first slot says what the others are, by the name of their category or of the automenu. |
| `frozen` | yes or no | Its name on the screen can be frozen while the rest scrolls. |
| `height` | number | How high its slot is, in points, if the user made it higher than what is in it. |

### Arrows

One of: `up-down`, `left-right`.

### Color

A color: #rrggbb, #rrggbbaa for a see-through one, or the name of a color of the theme, like "accent".

### Does

What runs: the name or path of a doo ("rename.py", "umodo:copy"), or an object whose first key says what kind of thing it is.

One of: text, [Call](#call), list of [Does](#does).

### Call

A call. One of the first eight keys says what is called.

| Key | Value | Meaning |
| --- | --- | --- |
| `doo` | text | A doo: a code file, a program, or one that a program brings ("boxcore:new-box"). |
| `doos` | text | A group of doos, by its .udoos file. |
| `menu` | text | Shows a menu, by its .umenu file. |
| `send` | text | Presses keys: "Ctrl+C", or several after each other: "Ctrl+A Ctrl+C". |
| `types` | text | Types a text. |
| `open` | text | Opens a file, a folder, a program or a page. |
| `seek` | text | Shows what a search finds: a .seek file, or the text of a search. |
| `workspace` | text | Restores a workspace, by its .uwork file. One of an app or of an area with its folder: "app-explorer/Reading.uwork". |
| `with` | object | Values for its inputs. "{selection}" stands for what is selected, "=…" for a formula. |

### Hotkey

A hotkey: keys, and what they run in which contexts. `hotkey` is pressed, `hotstring` is typed.

| Key | Value | Meaning |
| --- | --- | --- |
| `hotkey` | text | The keys, the held ones first: "Ctrl+Shift+G", "CapsLock+D", "LAlt+LMouse". Any key can be held. [KeyG] is the key in that place, whatever is printed on it. |
| `hotstring` | text | Letters that are typed: "##", "btw". |
| `id` | text | Its name, so that a user's own set can change it. |
| `type` | [HotkeyType](#hotkeytype) | "press" if left out. |
| `does` | [Does](#does) | What it runs. |
| `does-twice` | [Does](#does) | What it runs when pressed twice, for the type "twice". |
| `does-after` | [Does](#does) | What it runs when it is let go, for the type "drag". |
| `when` | list of [Context](#context) | Contexts that must all hold. For one or the other, there are two hotkeys. |
| `within` | [Duration](#duration) | How long it waits for the second press ("twice"), or how quick the press must be ("quick"). |
| `still` | number | For "quick": how far the mouse may move meanwhile, in points. |
| `every` | [Duration](#duration) | For "loop": the time between two runs. |
| `times` | whole number | For "loop": the most runs. Without it, until the key is released. |
| `then` | text | For a hotstring: what must be typed after it, or "nothing" to run at once. Without it, a space or punctuation. |
| `passes` | yes or no | The keys also do what they usually do. |
| `stays` | yes or no | For a hotkey of a menu: the menu stays open, and shows what has changed. |
| `off` | yes or no | Turned off. |
| `title` | text | Its name for people. Without it, the keys and the type: "Ctrl+G (Press)". |
| `about` | text | What it is for. |
| `infos` | [Infos](#infos) |  |

### HotkeyType

- `press`: Runs once when the last key goes down.
- `drag`: It lasts as long as the key is held: the last key or button that it presses stays down until then.
- `twice`: One thing when pressed once, another when pressed twice.
- `loop`: Again and again while the key is held.
- `release`: When the key goes up, whatever else it did.
- `quick`: Only if the key goes up again soon, and the mouse has hardly moved.

### Context

A condition: the name of a context that a program brings ("boxcore:caret-in-stak"), or an object that says what must hold.

One of: text, [Holds](#holds).

### Holds

Conditions; all that are named must hold.

| Key | Value | Meaning |
| --- | --- | --- |
| `app` | [OneOrMany](#oneormany) | The program in front: "blender.exe", or several of which one is. |
| `window` | text | Text in the title of the window in front. * and ? work as in a search. |
| `area` | text | The area of Umodo under the mouse: "Explorer/Contents". |
| `text-field` | yes or no | Whether the cursor is in a field for text. |
| `track` | text | The latest value on a track of trakore, compared as in a search: {"track": "app.idle", "is": ">5m"}. |
| `variable` | text | A variable that doos and hotkeys can set. |
| `is` | any | What the track or the variable must be: "draw", ">5", "3..5". Without it, anything but nothing, false or 0. |
| `hours` | 2 × text | Between two times of the day: ["22:00", "06:00"]. |
| `days` | list of [Day](#day) | On these days. |
| `system` | [OneOrMany](#oneormany) | "windows", "linux", "macos", "android" or "ios", or several of them. |
| `device` | [OneOrMany](#oneormany) | The name of the device, as `umodo.json` says it, or several of which it is one. |
| `if` | text | A formula over the infos of what is selected, like "rating > 3". |
| `not` | [Context](#context) | What must not hold. |

### OneOrMany

One text, or a list of them.

One of: text, list of text.

### Day

One of: `mon`, `tue`, `wed`, `thu`, `fri`, `sat`, `sun`.

### Menulet

A menu that opens from a button: a .umenu file, or its layout.

One of: text, [TilesOfPart](#tilesofpart).

### Side

One of: `right`, `left`, `up`, `down`.

### Sizes

- `fit`: As large as what is in it.
- `even`: All as large as each other.

### Narrow

- `scroll`
- `wrap`: Slots that don't fit go to the next line.
- `steps`: Scrolls slot by slot, with an arrow at the edge.

### Fold

One of: `open`, `closed`.

### PaneLook

- `none`
- `raised`: A box lighter than what it lies on.
- `sunken`: A box darker than what it lies on.
- `hole`: An edge with a shadow inwards.
- `moat`: A thicker border around the slots.
- `lines`: Thin lines between the slots, as in a table.

### ColumnOfPart

A pane whose slots are on top of each other. Each is as high as what is in it, unless something else is said.

| Key | Value | Meaning |
| --- | --- | --- |
| `column` (needed) | list of [Part](#part) | Its slots, from top to bottom. |
| `sizes` | [Sizes](#sizes) | "even": all slots are as high as each other. |
| `narrow` | [Narrow](#narrow) | What it does when there isn't enough room. |
| `id` | text | A name, so that other parts of the file can speak of it. |
| `title` | text | A header above it. |
| `icon` | text | The icon in the header. |
| `fold` | [Fold](#fold) | Whether it can be folded away, and how it is at first. Without it, it can't. |
| `look` | list of [PaneLook](#panelook) | What is drawn below or around its slots, from the outside in. |
| `each` | yes or no | The look goes around each slot rather than around all of them. |
| `tint` | number | A hue from 0 to 360 that tints it. The theme decides how strongly. |

### BesideOfPart

Panes next to each other.

| Key | Value | Meaning |
| --- | --- | --- |
| `beside` (needed) | list of [TilesOfPart](#tilesofpart) | From left to right. |
| `widths` | list of number | The share of the width that each gets, like [0.6, 0.4]. Only if the user set them. |
| `id` | text | A name, so that other parts of the file can speak of it. |
| `title` | text | A header above it. |
| `icon` | text | The icon in the header. |
| `fold` | [Fold](#fold) | Whether it can be folded away, and how it is at first. Without it, it can't. |
| `look` | list of [PaneLook](#panelook) | What is drawn below or around its slots, from the outside in. |
| `each` | yes or no | The look goes around each slot rather than around all of them. |
| `tint` | number | A hue from 0 to 360 that tints it. The theme decides how strongly. |

### StackedOfPart

Panes on top of each other. Each is as high as what is in it.

| Key | Value | Meaning |
| --- | --- | --- |
| `stacked` (needed) | list of [TilesOfPart](#tilesofpart) | From top to bottom. |
| `id` | text | A name, so that other parts of the file can speak of it. |
| `title` | text | A header above it. |
| `icon` | text | The icon in the header. |
| `fold` | [Fold](#fold) | Whether it can be folded away, and how it is at first. Without it, it can't. |
| `look` | list of [PaneLook](#panelook) | What is drawn below or around its slots, from the outside in. |
| `each` | yes or no | The look goes around each slot rather than around all of them. |
| `tint` | number | A hue from 0 to 360 that tints it. The theme decides how strongly. |

### Example

| Key | Value | Meaning |
| --- | --- | --- |
| `with` (needed) | object | Its inputs. |
| `gives` | object | The outputs that it should give. |
| `about` | text |  |
