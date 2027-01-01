# Edit (`cura/1`)

An edit of pictures, video and sound: tracks of clips, with their effects, and the prompts that made them. The media stay as they are.

- Files: `name.cura`
- Used by: Curator
- Kind: one JSON object
- JSON Schema: [schema](schemas/cura-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`Short cut.cura`](examples/Short%20cut.cura)

```json
{
  "umodo": "cura/1",
  "title": "Short cut",
  "size": [1920, 1080],
  "fps": "30000/1001",
  "media": {
    "talk": {
      "file": "talk.mp4",
      "hash": "blake3:aa01bb02cc03dd04ee05ff060718293a4b5c6d7e8f90a1b2c3d4e5f607182930"
    }
  },
  "draws-with": "draw/1",
  "fonts": ["Segoe UI"],
  "tracks": [
    {
      "track": "picture",
      "title": "Main",
      "clips": [
        {"media": "talk", "from": 12.4, "length": 8},
        {"transition": "fade", "length": 0.5},
        {
          "media": "talk",
          "from": 61,
          "length": 14.25,
          "speed": 1.25,
          "effects": [
            {
              "effect": "umodo:color",
              "with": {"saturation": 1.2},
              "made-by": {
                "prompt": "make the skin tones warmer",
                "model": "claude-opus-5-6",
                "time": "2026-12-26T09:12:03Z"
              }
            }
          ]
        },
        {
          "media": "map.png",
          "length": 4,
          "place": {"scale": 1, "keys": {"scale": [{"t": 0, "v": 1}, {"t": 4, "v": 1.3, "then": "ease"}]}}
        }
      ]
    },
    {
      "track": "picture",
      "title": "Over it",
      "clips": [
        {"draw": "../Timeline.draw", "objects": ["q8r1"], "role": "stroke", "start": 9, "length": 2.5},
        {"text": ["Porto, ", {"bold": "July"}], "start": 22.5, "length": 3, "place": {"at": [960, 900]}}
      ]
    },
    {"track": "sound", "clips": [{"media": "music.flac", "gain": -12}]}
  ],
  "markers": [{"marker": "Laugh", "at": 10.2, "length": 1.5, "infos": {"rating": 5}}]
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `tracks` (needed) | list of [Track](#track) | The tracks, from the back to the front. Sound tracks are mixed. |
| `size` | 2 × number | Width and height in pixels. |
| `fps` | [Fps](#fps) | Frames per second: 30, or "30000/1001" for exactly that. |
| `length` | number | How long it is. Without it, until the last clip ends. 0 for a picture. |
| `ground` | [Color](#color) | What is behind everything. |
| `media` | names with [Link](#link) | Media that are used several times, by a name. A clip then only says the name: {"media": "talk"}. |
| `markers` | list of [Marker](#marker) |  |
| `fonts` | list of text | The fonts that its texts use, so that a missing one is noticed. |
| `draws-with` | text | The version of the drawdoo format that its layers were made with, like "draw/1". |
| `proxy` | [Link](#link) | A small video of it, to be played where Curator doesn't run. |

### Track

A track: clips one after the other.

| Key | Value | Meaning |
| --- | --- | --- |
| `track` (needed) | [TrackKind](#trackkind) |  |
| `clips` (needed) | list of [Clip](#clip) | From the first to the last. Each begins where the one before ends, unless it says when it starts. |
| `title` | text |  |
| `off` | yes or no | Not seen or not heard. |
| `locked` | yes or no |  |
| `gain` | number | How loud, in decibels: 0 changes nothing. |
| `effects` | list of [Effect](#effect) |  |

### TrackKind

One of: `picture`, `sound`, `text`.

### Clip

A clip. One of the first six keys says what it is.

| Key | Value | Meaning |
| --- | --- | --- |
| `media` | [Link](#link) | A picture, a video or a sound: a file, or a name from `media`. |
| `text` | [Rich](#rich) | A text. |
| `draw` | [Link](#link) | Objects of a drawdoo: its file. |
| `edit` | [Link](#link) | Another edit inside of this one. |
| `gap` | number | Nothing, for this long. |
| `transition` | text | How the clip before it turns into the one after it: "fade", "wipe". `length` says how long that takes. |
| `id` | text |  |
| `title` | text |  |
| `start` | number | When it begins, for a clip that lies on its own rather than behind the one before. |
| `from` | number | The part of the medium that is used begins here. |
| `length` | number | How long the clip is. The last one of a track can leave it out, and then goes on for as long as the edit does. |
| `speed` | number | How fast it plays: 2 is twice as fast, -1 is backwards. |
| `objects` | list of text | The objects of a drawdoo that are used, by their ids. Without it, all. |
| `role` | [Role](#role) | What the drawdoo does here. |
| `baked` | yes or no | The drawdoo is a copy that no longer follows the one in the space. |
| `place` | [Placing](#placing) |  |
| `gain` | number | How loud, in decibels. |
| `effects` | list of [Effect](#effect) |  |
| `infos` | [Infos](#infos) | The infos of this clip. |
| `off` | yes or no |  |
| `made-by` | [Made](#made) | How it was made, if an AI made it. |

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
| `part` | text | Which part of it is meant: "page=3", "title=Costs" (a title in the text), "t=10,20" (seconds), "xywh=percent:10,10,50,50", "sheet=Costs", "box=c7k2". |
| `title` | text | The name to show. |
| `paths` | object | Where it was last found on each device: the device's name and the whole path. |
| `space-id` | text | The id of the space that the path starts from, for files that are passed from one space to another. |
| `ids` | list of text | The numbers that disks gave it: the file system, the number of the disk, the number of the file, as in "ntfs:60ce708e9c336bbd:5000000012ab4". Linux gives the number of a deleted file to the next one: behind a dot follows which file it is that has this number, as in "ext4:0e1b3a77c2d4f689:24409e.6d7c39a0". |
| `size` | whole number | Bytes. |
| `changed` | text | When it was last changed. |
| `created` | text | When it was made. Together with its number, it stays the same wherever the file goes on a disk, and however it is changed. |
| `quick` | text | A fast fingerprint, "qf1:3f9a…": BLAKE3 of the size and of the beginning, the middle and the end. |
| `hash` | text | The fingerprint of the whole content, like "blake3:af13…". |
| `names` | list of text | Names that it had before. |
| `web` | list of text | Where it is on the web, or where it came from. |
| `seen` | text | When it was last found. |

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

### Color

A color: #rrggbb, #rrggbbaa for a see-through one, or the name of a color of the theme, like "accent".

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

### Duration

How long: "250ms", "1.5s", "1h30m", "4d".

### Menulet

A menu that opens from a button: a .umenu file, or its layout.

One of: text, [TilesOfPart](#tilesofpart).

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

### Side

One of: `right`, `left`, `up`, `down`.

### Role

- `mask-intersect`
- `shape`: It is drawn into the picture.
- `mask-add`: Only what lies inside of it is seen of the tracks below.
- `mask-subtract`: What lies inside of it is cut out.
- `path`: The clip before it moves along it.
- `stroke`: It is drawn on over time.
- `bubble`: A speech bubble with a text in it.

### Placing

Where a clip is in the picture.

| Key | Value | Meaning |
| --- | --- | --- |
| `at` | 2 × number | Its center, in pixels. |
| `scale` | number | 1 is its own size. |
| `turn` | number | Degrees clockwise. |
| `solid` | number | How solid it is, from 0 to 1. |
| `crop` | 4 × number | What is seen of it: left, top, width, height, in its own pixels. |
| `keys` | names with list of [Key](#key) | How these change over time. |

### Key

A moment of something that changes over time.

| Key | Value | Meaning |
| --- | --- | --- |
| `t` (needed) | number | Seconds from the beginning of the clip. |
| `v` (needed) | any |  |
| `then` | any | How it goes on from here: "linear", "hold", "ease", or the four numbers of a curve. |

### Effect

An effect: a doo that is good for effects.

| Key | Value | Meaning |
| --- | --- | --- |
| `effect` (needed) | text | Its name: "umodo:blur", "film-grain.py". |
| `with` | object | Its values. |
| `keys` | names with list of [Key](#key) | Those that change over time. |
| `mask` | [Mask](#mask) | Where it works, if not everywhere: objects of a drawdoo. |
| `off` | yes or no |  |
| `made-by` | [Made](#made) |  |

### Mask

| Key | Value | Meaning |
| --- | --- | --- |
| `draw` (needed) | [Link](#link) |  |
| `objects` | list of text |  |
| `as` | [MaskWay](#maskway) | How it goes with the masks before it. |
| `soft` | number | How soft its edge is, in pixels. |
| `inverted` | yes or no |  |

### MaskWay

One of: `add`, `subtract`, `intersect`.

### Made

How an AI or a person made something, so that it can be found and done again.

| Key | Value | Meaning |
| --- | --- | --- |
| `prompt` | text | What was asked for. |
| `model` | text | Which model or program did it. |
| `with` | object |  |
| `from` | list of [Link](#link) | What it was made from. |
| `time` | text |  |
| `others` | list of [Link](#link) | The other results of the same attempt. |

### Fps

Frames per second: a number, or a fraction like "30000/1001".

One of: number, text.

### Marker

A named moment or stretch.

| Key | Value | Meaning |
| --- | --- | --- |
| `marker` (needed) | text |  |
| `at` (needed) | number |  |
| `length` | number |  |
| `tint` | number |  |
| `infos` | [Infos](#infos) |  |
