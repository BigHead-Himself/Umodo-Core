# Drawdoo (`draw/1`)

Objects drawn on a screen, a picture, a video or a canvas. It holds all that is needed to draw them, but the pictures and videos.

- Files: `name.draw`
- Used by: Drawdoo
- Kind: one JSON object
- JSON Schema: [schema](schemas/draw-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`Timeline.draw`](examples/Timeline.draw)

```json
{
  "umodo": "draw/1",
  "title": "Timeline",
  "made": "2026-12-26T09:12:03Z",
  "changed": "2026-12-26T09:14:40Z",
  "seq": 9,
  "space": {"on": "canvas"},
  "objects": [
    {
      "object": "line",
      "id": "a1b2",
      "name": "line-1",
      "points": [[0, 200], [900, 200]],
      "color": "#9aa0b4",
      "width": 3
    },
    {
      "object": "circle",
      "id": "k3f9",
      "name": "circle-2",
      "closed": true,
      "points": [[80, 160], [120, 200], [80, 240], [40, 200]],
      "color": "#6ee7c5",
      "fill": "#6ee7c540",
      "width": 4,
      "curve": 1,
      "text": ["Lisbon, ", {"bold": "9 days"}],
      "looks": {"like": "a mint circle at the left end of the line", "area": [40, 160, 80, 80]}
    },
    {
      "object": "free",
      "id": "m2p7",
      "name": "free-3",
      "points": [[130, 180], [190, 140], {"at": [260, 130], "width": 7}, [330, 150], [380, 182]],
      "color": "#ff8800",
      "width": 4,
      "curve": 1
    },
    {
      "object": "arrow",
      "id": "q8r1",
      "name": "the train",
      "named": true,
      "arrow": true,
      "points": [[430, 110], [430, 180]],
      "color": "#ffffff",
      "width": 3,
      "comments": ["3.2 hours"],
      "points-at": [{"by": "end", "at": [430, 180], "object": "a1b2"}]
    },
    {
      "object": "picture",
      "id": "v4w6",
      "name": "picture-5",
      "closed": true,
      "points": [
        {"at": [600, 40], "pixel": [0, 0]},
        {"at": [840, 40], "pixel": [1200, 0]},
        {"at": [840, 160], "pixel": [1200, 600]},
        {"at": [600, 160], "pixel": [0, 600]}
      ],
      "locks": ["proportions", "turn"],
      "media": {
        "file": {
          "file": "pictures/porto.jpg",
          "idek": "0193f2a0-7c1e-7b3a-9d55-2f1e8c0a4b6d",
          "hash": "blake3:5ad1c7e09b3f4826a1d0e9c8b7f65432100f1e2d3c4b5a69788796a5b4c3d2e1"
        },
        "size": [1200, 600],
        "tune": [0, 1.2, 1],
        "source": "https://example.org/porto.jpg"
      }
    }
  ]
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `space` (needed) | [Space](#space) | What the coordinates mean. |
| `objects` (needed) | list of [Object](#object) | From the back to the front. |
| `made` | text |  |
| `changed` | text |  |
| `seq` | whole number | The number of its last change in its history. |

### Space

What the coordinates are on. They go to the right and down, in pixels of the screen, the picture or the video, or in points of the canvas.

| Key | Value | Meaning |
| --- | --- | --- |
| `on` (needed) | [On](#on) |  |
| `file` | [Link](#link) | The picture or the video that is drawn on. |
| `size` | 2 × number | The size of the picture, the video or the whole desktop. |
| `origin` | 2 × number | Where the desktop begins, if some monitor lies left of or above the main one. |
| `monitors` | list of [Monitor](#monitor) |  |

### On

One of: `screen`, `picture`, `video`, `canvas`.

### Link

A file, a folder, a page on the web or an item: its address, or an object with the address and what helps to find it again when it has been moved. Paths are written with /, from the folder of the file that says them.

One of: text, [Target](#target).

### Target

What a link points to, and every way to find it again. They are tried from the cheapest to the dearest: the path, the paths on this device, the number that the disk gave the file, a file of the same name and size, the same content. Whoever finds it writes down where, so that the next time takes one try.

| Key | Value | Meaning |
| --- | --- | --- |
| `file` | text | The path of the file, from the folder of the file that says it. |
| `folder` | text | The path of the folder, if it is a folder. |
| `item` | text | Its item in Umodex. |
| `part` | text | Which part of it is meant: "page=3", "heading=Costs", "t=10,20" (seconds), "xywh=percent:10,10,50,50", "sheet=Costs", "box=c7k2". |
| `title` | text | The name to show. |
| `paths` | object | Where it was last found on each device: the device's name and the whole path. |
| `idek` | text | The idek that the path starts from, by its id, for files that are passed from one idek to another. |
| `ids` | list of text | The numbers that disks gave it: the file system, the number of the disk, the number of the file, as in "ntfs:60ce708e9c336bbd:5000000012ab4". Linux gives the number of a deleted file to the next one: behind a dot follows which file it is that has this number, as in "ext4:0e1b3a77c2d4f689:24409e.6d7c39a0". |
| `size` | whole number | Bytes. |
| `changed` | text | When it was last changed. |
| `created` | text | When it was made. Together with its number, it stays the same wherever the file goes on a disk, and however it is changed. |
| `quick` | text | A fast fingerprint, "qf1:3f9a…": BLAKE3 of the size and of the beginning, the middle and the end. |
| `hash` | text | The fingerprint of the whole content, like "blake3:af13…". |
| `names` | list of text | Names that it had before. |
| `web` | list of text | Where it is on the web, or where it came from. |
| `seen` | text | When it was last found. |

### Monitor

| Key | Value | Meaning |
| --- | --- | --- |
| `area` (needed) | 4 × number | Left, top, width, height. |
| `free` | 4 × number | The same without the taskbar. |
| `scale` | number | How large things are shown: 1.5 is 150 %. |
| `main` | yes or no | The main one. |

### Object

An object: its points, joined in their order.

| Key | Value | Meaning |
| --- | --- | --- |
| `object` (needed) | [Kind](#kind) | What it was drawn as. |
| `points` (needed) | list of [Point](#point) | Its points, joined in this order: [x, y], or an object that says more about the point. |
| `id` | text | Its name in the files, four or more small letters and digits. It never changes. If it is missing, Umodo fills it in. |
| `name` | text | Its name for people, like "circle-4". |
| `named` | yes or no | The user chose that name. |
| `closed` | yes or no | The last point is joined to the first. |
| `arrow` | yes or no | It has a head at its last point. |
| `color` | [Color](#color) | The color of its line. |
| `fill` | [Color](#color) | The color inside. Without it, nothing. |
| `width` | number | How thick its line is. Points can have their own. |
| `curve` | number | How smoothly its line goes through the points: 0 is a corner, 1 is round, -1 bends the other way. Points can have their own. |
| `made` | text |  |
| `changed` | text |  |
| `in` | text | The object that it moves, turns and grows with. |
| `takes-in` | yes or no | New objects drawn on it go into it. |
| `locks` | list of [Lock](#lock) | What can't be changed about it. |
| `untouchable` | yes or no | Clicks go through it. |
| `sticky` | yes or no | It stays on the screen and can be used while the drawing is otherwise put away. |
| `media` | [Media](#media) | The picture or video that fills it. |
| `text` | [Rich](#rich) | Text that flows inside it. |
| `comments` | list of text |  |
| `points-at` | list of [PointsAt](#pointsat) | What it points at on the screen, found when it was drawn. |
| `first` | [First](#first) | What it was when it was made, for putting single settings back. |
| `looks` | [LooksLike](#lookslike) | What it looks like, in words and numbers, for readers that can't draw. Written by Umodo; nothing depends on it. |

### Kind

One of: `free`, `point`, `line`, `arrow`, `rectangle`, `square`, `ellipse`, `circle`, `triangle`, `pentagon`, `hexagon`, `polygon`, `shape`, `picture`.

### Point

A point of an object.

One of: 2 × number, [PointMore](#pointmore).

### PointMore

What a point has of its own.

| Key | Value | Meaning |
| --- | --- | --- |
| `at` (needed) | 2 × number |  |
| `width` | number |  |
| `curve` | number |  |
| `round` | 2 × number | How far its rounded corner reaches along the line before it and after it. |
| `even` | yes or no | Both sides of the rounded corner reach as far. |
| `turn` | 2 × number | How far the line's direction before and after the point is turned from what follows by itself, in degrees. |
| `reach` | 2 × number | How far those directions reach: 1 is as in a circle. |
| `pixel` | 2 × number | For a picture that goes with its points: the pixel of the picture that is here. |
| `hidden` | yes or no | Nothing shows where it is, and nobody can take hold of it. The line stays as it is. |
| `id` | text | Its name, if something else speaks of it. |

### Color

A color: #rrggbb, #rrggbbaa for a see-through one, or the name of a color of the theme, like "accent".

### Lock

- `size`
- `place`
- `turn`
- `proportions`: Its height stays in proportion to its width.

### Media

A picture or a video in an object.

| Key | Value | Meaning |
| --- | --- | --- |
| `file` (needed) | [Link](#link) |  |
| `size` | 2 × number | Its size in pixels. |
| `fill` | [Fill](#fill) |  |
| `frame` | 3 × 2 × number | For "mirror" and "edge": where its left upper corner is, and how it goes from there to the right and down. |
| `tune` | 3 × number | Changes its colors: the hue turned by degrees, saturation and lightness times this. [0, 1, 1] changes nothing. |
| `solid` | number | How solid it is, from 0 to 1. |
| `source` | text | Where it came from: a path, or an address on the web. |
| `play` | 2 × number | For a video: from where to where it is played, in seconds. |

### Fill

- `stretch`: It goes with the points: moving one of them bends it.
- `mirror`: It stays where it is, repeated as in a mirror outside of its edges.
- `edge`: It stays where it is, with the color of its edge outside of them.

### Rich

Text: a plain one, or a list of pieces, some of which are formatted or are controls.

One of: text, list of [Piece](#piece).

### Piece

A piece of text: a plain text, a formatted one like {"bold": "a third more"}, or a control like {"checkbox": true}. Formatted pieces can hold pieces again.

One of: text, object, [Part](#part).

| Key | Value | Meaning |
| --- | --- | --- |
| `bold` | [Rich](#rich) | Bold text. |
| `italic` | [Rich](#rich) | Italic text. |
| `underlined` | [Rich](#rich) | Underlined text. |
| `struck` | [Rich](#rich) | Text that is struck through. |
| `code` | [Rich](#rich) | Code, or a file name. |
| `marked` | [Rich](#rich) | Text on a colored ground, as from a marker. `color` says which. |
| `colored` | [Rich](#rich) | Text in the color in `color`. |
| `small` | [Rich](#rich) | Smaller text. |
| `large` | [Rich](#rich) | Larger text. |
| `raised` | [Rich](#rich) | Higher than the line, like the 2 in m². |
| `lowered` | [Rich](#rich) | Lower than the line, like the 2 in H₂O. |
| `link` | [Rich](#rich) | Text that opens what `to` says, or goes to the `part` of this file. |
| `note` | [Rich](#rich) | A footnote: a mark in the text, and this text at the bottom of the page. |
| `math` | [Rich](#rich) | A formula, written as in LaTeX. |
| `tag` | [Rich](#rich) | A tag, without the #. |
| `info` | [Rich](#rich) | The value of this info of the box, which changes with it. |
| `color` | [Color](#color) |  |
| `to` | [Link](#link) | Where a link goes. |
| `part` | text | Which part of it: "box=c7k2", "page=3". |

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
| `lines` | whole number | How many lines high a field is. |
| `as` | text | How a graph or a list is shown. |
| `arrows` | [Arrows](#arrows) | Little arrows beside it, to go up and down. |
| `big` | yes or no | A larger, round button with only an icon. |
| `round` | yes or no | Drawn around a circle instead of along a line. |
| `tint` | [Color](#color) | Its color, where it has one of its own. |
| `does` | [Does](#does) | What runs when it is clicked, or when its value changes. |
| `keys` | list of [Hotkey](#hotkey) | More hotkeys that hold while the mouse is over it, like {"hotkey": "Ctrl+LMouse", "does": "umodo:select"}. |
| `menu` | [Menulet](#menulet) | The menu that it opens: a file, or what lies in it. |
| `from` | text | Where its value comes from: another part ("zoom"), an info ("rating"), or a formula ("=width / 2"). |
| `only-if` | text | It is only there while this formula is true. |
| `shows` | list of text | Which of a doo's inputs and outputs are shown. |
| `with` | object | Values for the inputs of a doo that aren't shown. |
| `inside` | [TilesOfPart](#tilesofpart) | What lies in it, for a button that is a region of its own. |
| `badge` | text | The category it belongs to, shown as a badge. |
| `grows` | [Side](#side) | For an automenu: where the next slots go, "right", "left", "up" or "down". Without it, where there is room. |
| `category-first` | yes or no | For an automenu: its first slot holds the name of its category. |
| `frozen` | yes or no | Its name on the screen can be frozen while the rest scrolls. |

### Choice

One of several things to choose from.

One of: text, number, object.

| Key | Value | Meaning |
| --- | --- | --- |
| `choice` (needed) | any | The value. |
| `title` | text | What people see. |
| `icon` | text |  |
| `tip` | text |  |

### Arrows

One of: `up-down`, `left-right`.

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
| `workspace` | text | Restores a workspace, by its .uwork file. |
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
| `when` | list of [Context](#context) | Contexts that must all hold. For one or the other, there are two hotkeys. |
| `within` | [Duration](#duration) | How long it waits for the second press ("twice"), or how quick the press must be ("quick"). |
| `still` | number | For "quick": how far the mouse may move meanwhile, in points. |
| `every` | [Duration](#duration) | For "loop": the time between two runs. |
| `times` | whole number | For "loop": the most runs. Without it, until the key is released. |
| `then` | text | For a hotstring: what must be typed after it, or "nothing" to run at once. Without it, a space or punctuation. |
| `passes` | yes or no | The keys also do what they usually do. |
| `off` | yes or no | Turned off. |
| `title` | text | Its name for people. Without it, the keys and the type: "Ctrl+G (Press)". |
| `about` | text | What it is for. |
| `infos` | [Infos](#infos) |  |

### HotkeyType

- `press`: Runs once when the last key goes down.
- `drag`: The same, for something that lasts as long as the key is held.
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
| `if` | text | A formula over the infos of what is selected, like "rating > 3". |
| `not` | [Context](#context) | What must not hold. |

### OneOrMany

One text, or a list of them.

One of: text, list of text.

### Day

One of: `mon`, `tue`, `wed`, `thu`, `fri`, `sat`, `sun`.

### Duration

How long: "250ms", "1.5s", "1h30m", "4d".

### Menulet

A menu that opens from a button: a .umenu file, or its layout.

One of: text, [TilesOfPart](#tilesofpart).

### TilesOfPart

How things lie: {"row": […]} and {"column": […]} for the slots of one pane, {"beside": […]} and {"stacked": […]} for panes. Anything else is a slot.

One of: [Row](#row), [Column](#column), [Beside](#beside), [Stacked](#stacked), [Part](#part).

| Key | Value | Meaning |
| --- | --- | --- |
| `row` | any |  |
| `column` | any |  |
| `beside` | any |  |
| `stacked` | any |  |

### Row

Slots of one pane, next to each other. They are as wide as each other, unless something else is said.

| Key | Value | Meaning |
| --- | --- | --- |
| `row` (needed) | list of [TilesOfPart](#tilesofpart) | From left to right. |
| `widths` | list of number | The share of the whole that each gets, like [0.6, 0.4]. Only if the user set them. |
| `sizes` | [Sizes](#sizes) | "fit": each slot as large as what is in it. "even": all as large as each other. |
| `id` | text | A name, so that other parts of the file can speak of it. |
| `title` | text | A header above it. |
| `icon` | text | The icon in the header. |
| `fold` | [Fold](#fold) | Whether it can be folded away, and how it is at first. Without it, it can't. |
| `look` | list of [Look](#look) | What is drawn below or around its slots, from the outside in. |
| `each` | yes or no | The look goes around each slot rather than around all of them. |
| `tint` | number | A hue from 0 to 360 that tints it. The theme decides how strongly. |
| `narrow` | [Narrow](#narrow) | What it does when there isn't enough room. |
| `width` | number | How wide it is, in points. For the towers of a menu and the panes of a box. |
| `app` | text | For the areas of a window: the app that all of them belong to. |

### Sizes

- `fit`: As large as what is in it.
- `even`: All as large as each other.

### Fold

One of: `open`, `closed`.

### Look

- `none`
- `raised`: A box lighter than what it lies on.
- `sunken`: A box darker than what it lies on.
- `hole`: An edge with a shadow inwards.
- `moat`: A thicker border around the slots.
- `lines`: Thin lines between the slots, as in a table.

### Narrow

- `scroll`
- `wrap`: Slots that don't fit go to the next line.
- `steps`: Scrolls slot by slot, with an arrow at the edge.

### Column

Slots of one pane, on top of each other. Each is as high as what is in it, unless something else is said.

| Key | Value | Meaning |
| --- | --- | --- |
| `column` (needed) | list of [TilesOfPart](#tilesofpart) | From top to bottom. |
| `heights` | list of number | The share of the whole that each gets, like [0.6, 0.4]. Only if the user set them. |
| `sizes` | [Sizes](#sizes) | "fit": each slot as large as what is in it. "even": all as large as each other. |
| `id` | text | A name, so that other parts of the file can speak of it. |
| `title` | text | A header above it. |
| `icon` | text | The icon in the header. |
| `fold` | [Fold](#fold) | Whether it can be folded away, and how it is at first. Without it, it can't. |
| `look` | list of [Look](#look) | What is drawn below or around its slots, from the outside in. |
| `each` | yes or no | The look goes around each slot rather than around all of them. |
| `tint` | number | A hue from 0 to 360 that tints it. The theme decides how strongly. |
| `narrow` | [Narrow](#narrow) | What it does when there isn't enough room. |
| `width` | number | How wide it is, in points. For the towers of a menu and the panes of a box. |
| `app` | text | For the areas of a window: the app that all of them belong to. |

### Beside

Panes next to each other.

| Key | Value | Meaning |
| --- | --- | --- |
| `beside` (needed) | list of [TilesOfPart](#tilesofpart) | From left to right. |
| `widths` | list of number | The share of the whole that each gets, like [0.6, 0.4]. Only if the user set them. |
| `sizes` | [Sizes](#sizes) | "fit": each slot as large as what is in it. "even": all as large as each other. |
| `id` | text | A name, so that other parts of the file can speak of it. |
| `title` | text | A header above it. |
| `icon` | text | The icon in the header. |
| `fold` | [Fold](#fold) | Whether it can be folded away, and how it is at first. Without it, it can't. |
| `look` | list of [Look](#look) | What is drawn below or around its slots, from the outside in. |
| `each` | yes or no | The look goes around each slot rather than around all of them. |
| `tint` | number | A hue from 0 to 360 that tints it. The theme decides how strongly. |
| `narrow` | [Narrow](#narrow) | What it does when there isn't enough room. |
| `width` | number | How wide it is, in points. For the towers of a menu and the panes of a box. |
| `app` | text | For the areas of a window: the app that all of them belong to. |

### Stacked

Panes on top of each other.

| Key | Value | Meaning |
| --- | --- | --- |
| `stacked` (needed) | list of [TilesOfPart](#tilesofpart) | From top to bottom. |
| `heights` | list of number | The share of the whole that each gets, like [0.6, 0.4]. Only if the user set them. |
| `sizes` | [Sizes](#sizes) | "fit": each slot as large as what is in it. "even": all as large as each other. |
| `id` | text | A name, so that other parts of the file can speak of it. |
| `title` | text | A header above it. |
| `icon` | text | The icon in the header. |
| `fold` | [Fold](#fold) | Whether it can be folded away, and how it is at first. Without it, it can't. |
| `look` | list of [Look](#look) | What is drawn below or around its slots, from the outside in. |
| `each` | yes or no | The look goes around each slot rather than around all of them. |
| `tint` | number | A hue from 0 to 360 that tints it. The theme decides how strongly. |
| `narrow` | [Narrow](#narrow) | What it does when there isn't enough room. |
| `width` | number | How wide it is, in points. For the towers of a menu and the panes of a box. |
| `app` | text | For the areas of a window: the app that all of them belong to. |

### Side

One of: `right`, `left`, `up`, `down`.

### PointsAt

Something on the screen that an object points at.

| Key | Value | Meaning |
| --- | --- | --- |
| `by` (needed) | text | Which part of it points there: the "start", the "middle" or the "end" of its line, or "inside" for what a closed one goes around. |
| `at` (needed) | 2 × number |  |
| `window` | text | The title of the window there. |
| `app` | text | Its program: "blender.exe". |
| `element` | text | The button, field or text there. |
| `type` | text | What that is: "button", "edit". |
| `within` | text | What it is in, if it has no name itself: "Toolbar". |
| `area` | 4 × number | Where it is: left, top, width, height. |
| `object` | text | The object of this drawdoo that is there. |

### First

How an object was when it was made.

| Key | Value | Meaning |
| --- | --- | --- |
| `color` | [Color](#color) |  |
| `fill` | [Color](#color) |  |
| `width` | number |  |
| `curve` | number |  |
| `points` | list of [Point](#point) | Without them, they are the same as now, with their widths and curves. |

### LooksLike

| Key | Value | Meaning |
| --- | --- | --- |
| `like` | text | "a red arrow from the lower left to the upper right". |
| `area` | 4 × number | Left, top, width, height. |
| `length` | number | The length of its line. |
| `on` | text | The picture that it was drawn on, by its object's id, and where on it, in pixels of the picture: left, top, width, height. |
| `on-area` | 4 × number |  |
| `on-points` | list of 2 × number | Its points there, if they are few: where an arrow in a screenshot begins, and where it points. |
