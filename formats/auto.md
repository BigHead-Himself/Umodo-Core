# Automenu data (`auto/1`)

What an automenu sends each time that it runs: what it found, and if it wants, how that is shown and what it does.

- Files: sent between programs
- Used by: Menus
- Kind: one JSON object
- JSON Schema: [schema](schemas/auto-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`recent-files.json`](examples/recent-files.json)

```json
{
  "umodo": "auto/1",
  "found": [
    "C:/Work/Report/Report.stak",
    {
      "title": "Budget",
      "file": "C:/Work/Report/budget.xlsx",
      "icon": "table",
      "category": "Report",
      "infos": {"used": "2026-12-26T08:50:00Z"}
    },
    {
      "title": "Undo the last one",
      "does": "umodo:undo",
      "size": 0.5,
      "keys": [{"hotkey": "RMouse", "does": "umodo:undo-list"}]
    }
  ]
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `found` | list of [Item](#item) | What was found: paths, or items with infos. |
| `menus` | list of [Menu](#menu) | Whole menus, for an automenu that makes the menu itself. |
| `problem` | text | What went wrong, for people. |

### Item

A path, or an item with more.

One of: text, [Thing](#thing).

### Thing

Something that an automenu found.

| Key | Value | Meaning |
| --- | --- | --- |
| `title` | text | What people see. Without it, the file's name. |
| `file` | text | The file or folder that it is. |
| `icon` | text |  |
| `tip` | text |  |
| `infos` | [Infos](#infos) |  |
| `category` | text | The category it belongs to. |
| `size` | number | How much room it takes, compared with the others: 2 is twice as much. |
| `does` | [Does](#does) | What happens when it is clicked. |
| `with` | object | Values for what is done with it. |
| `keys` | list of [Hotkey](#hotkey) | More hotkeys over it. |
| `off` | yes or no | It is shown, but can't be used. |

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

### Menu

A menu. Its `type` says which of `layout` (standard), `left` and `right` (wings), `pies` (shine) or `rings` holds its slots.

| Key | Value | Meaning |
| --- | --- | --- |
| `umodo` (needed) | text | The type of the file and the version of its meaning, like "menu/1". Always the first key. |
| `title` | text | The name that people see. Without it, the file's own name. |
| `about` | text | A sentence or two for whoever reads the file, person or AI: what it is for, what to watch out for. |
| `needs` | list of text | What a program must know of to change this file without breaking it. One that doesn't know all of it only shows the file. |
| `icon` | text | An emoji, the name of one of Umodo's icons ("star"), or a picture file. |
| `tags` | list of text | Tags, without the #. "work/2026" is also found as "work". |
| `infos` | [Infos](#infos) | Infos of the file, written as in a jinfo. |
| `share` | [Share](#share) | Who made it and what others may do with it, for files that are passed on. |
| `type` | [MenuType](#menutype) |  |
| `layout` | [TilesOfPart](#tilesofpart) | Standard menus: how its panes and slots lie. It is as high as what is in it. |
| `width` | number | Standard menus: how wide it is, in points. Without it, as wide as what is in it. |
| `max-width` | number | Standard menus without a `width`: how wide it can get, in points. |
| `center` | [Part](#part) | The round slot in the middle of a radial menu. |
| `center-size` | number | How wide that slot is, in points. |
| `left` | list of [Face](#face) | Wings: the faces of the left side, from top to bottom. |
| `right` | list of [Face](#face) | Wings: the faces of the right side, from top to bottom. |
| `pies` | list of [Pie](#pie) | Shine: the pies, clockwise from the top. All are as large as each other. |
| `rings` | list of [Ring](#ring) | Rings, from the inside out. |
| `slices` | list of [Slice](#slice) | Rings: parts of the circle that stay one block from some ring outwards. |
| `turn` | number | How far a radial menu is turned, in degrees clockwise. |
| `upright` | yes or no | Letters stay upright in a menu that is turned, for scripts that can be written downwards. |
| `autos` | list of [Auto](#auto) | The automenus that fill parts of it. A slot {"auto": "recent"} is where the one called "recent" grows. It has its pane or its band to itself. |
| `joined` | list of [Joined](#joined) | Menus that are attached to one of its slots or edges, and move with it. A standard menu that is to stand beside another one is a menu of its own, too, and is attached to its edge. |
| `place` | [Place](#place) | Where it appears. |
| `look` | [Look](#look) | How it looks: a .ulook file, or the changes for this menu alone. |
| `stays` | yes or no | It stays open after something was clicked. |
| `keys` | list of [Hotkey](#hotkey) | Hotkeys that hold anywhere on the screen while it is open. Those that only hold over some of its items are the `keys` of a slot, of a category or of an automenu. |

### MenuType

- `standard`: Rectangles of rows and columns.
- `wings`: Straight steps to the left and right of a circle.
- `shine`: Rays around a circle, as from a sun.
- `rings`: Curves in rings around a circle.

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

### Color

A color: #rrggbb, #rrggbbaa for a see-through one, or the name of a color of the theme, like "accent".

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

### Face

Wings: a face, which is a part of one side.

| Key | Value | Meaning |
| --- | --- | --- |
| `steps` (needed) | list of [Band](#band) | Its steps, from top to bottom. Each holds its slots from the middle outwards: {"row": […]}, or a single slot. |
| `share` | number | Its share of the side. Without it, all are as large as each other. |
| `align` | [Align](#align) | Whether the steps are at its top, its bottom or its center. |
| `most` | whole number | The most steps, for a face that an automenu fills. More are scrolled. |

### Band

{"row": […]} for several slots. Anything else is a single slot.

One of: [Slots](#slots), [Part](#part).

### Slots

Wings and shine: a step, a ray or a head with several slots.

| Key | Value | Meaning |
| --- | --- | --- |
| `row` (needed) | list of [Part](#part) | Its slots. |
| `widths` | list of number | The share of the length that each gets, like [0.6, 0.4]. Only if the user set them. |
| `sizes` | [Sizes](#sizes) | "fit": each slot is as long as what is in it. Without it, all are as long as each other. |

### Align

One of: `center`, `top`, `bottom`.

### Pie

Shine: a pie. The heads are near the middle, the rays outside of them.

| Key | Value | Meaning |
| --- | --- | --- |
| `rays` | list of [Band](#band) | Its rays, next to each other, clockwise. Each holds its slots from the inside out: {"row": […]}, or a single slot. |
| `heads` | list of [Band](#band) | Its heads, from the inside out. Each holds its slots clockwise: {"row": […]}, or a single slot. |
| `most` | whole number | The most slots of a ray or a head, before an automenu begins another one. |

### Ring

Rings: a ring.

| Key | Value | Meaning |
| --- | --- | --- |
| `curves` (needed) | list of [CurveOrSlot](#curveorslot) | Its curves, clockwise. Each holds its slots clockwise: {"row": […]}, or a single slot. |
| `height` | number | How thick its curves are, in points. Without it, as thick as what is in them. |

### CurveOrSlot

{"row": […]} for several slots. Anything else is a single slot.

One of: [Curve](#curve), [Part](#part).

### Curve

Rings: a curve. Those that touch each other, with no edge of a slice between them, are one path, and as thick as the thickest of them.

| Key | Value | Meaning |
| --- | --- | --- |
| `row` (needed) | list of [Part](#part) | Its slots, clockwise. |
| `arc` | 2 × number | Where it begins and ends on the circle: 0 is at the top, 0.25 at the right. Without it, the curves share the ring evenly. |
| `height` | number | How thick it is, in points, if not as thick as its ring says. |
| `widths` | list of number | The share of the length that each slot gets, like [0.6, 0.4]. Only if the user set them. |
| `sizes` | [Sizes](#sizes) | "fit": each slot is as long as what is in it. Without it, all are as long as each other. |

### Slice

Rings: a slice. What lies outside of its first ring stays within its edges.

| Key | Value | Meaning |
| --- | --- | --- |
| `arc` (needed) | 2 × number | Where it begins and ends on the circle: 0 is at the top, 0.25 at the right. |
| `ring` | whole number | The ring that it begins at, from 0. |
| `most` | whole number | The most rings that an automenu makes in it. |

### Auto

An automenu that is used in a menu: what finds the things, and what is done with them.

| Key | Value | Meaning |
| --- | --- | --- |
| `auto` (needed) | text | The name by which the slots speak of it. |
| `runs` (needed) | [Does](#does) | The program or doo that finds the things, and sends them. |
| `slot` | [Part](#part) | What each slot looks like that it makes. "{title}", "{icon}", "{file}" and the names of infos stand for what was found: {"button": "{title}", "icon": "{icon}"}. |
| `does` | [Does](#does) | What happens with a thing when it is clicked, if the automenu doesn't say so itself. |
| `keys` | list of [Hotkey](#hotkey) | More hotkeys over each of its slots. |
| `categories` | list of [Category](#category) | What the things are sorted into. A slot with `shows` has only some of them: a menu can have several towers of one automenu. |
| `empty` | yes or no | Categories that nothing belongs to are shown, too. |
| `sort` | list of text | The order, by infos: ["rating desc", "title"]. |
| `most` | whole number | The most things that are shown. |
| `fresh` | yes or no | It runs again each time the menu opens. Without it, it keeps running, and what it sent last is shown at once. |

### Category

A category of an automenu, and what belongs to it.

| Key | Value | Meaning |
| --- | --- | --- |
| `category` (needed) | text | Its name. |
| `icon` | text |  |
| `tint` | [Color](#color) | Its color, where it has one of its own. |
| `entries` | list of text | What belongs to it: programs, like "firefox.exe", names of files, or titles. |
| `rest` | yes or no | Everything that belongs to no other category. |
| `keys` | list of [Hotkey](#hotkey) | More hotkeys over each of its things. |

### Joined

A menu attached to this one.

| Key | Value | Meaning |
| --- | --- | --- |
| `menu` (needed) | text | The other menu's file. |
| `slot` | text | The slot that it is attached to, by its `name`. |
| `edge` | [Edge](#edge) | Or the edge. |
| `on-hover` | yes or no | It opens only when the mouse is over that slot. Without it, both open together. |

### Edge

One of: `left`, `right`, `top`, `bottom`.

### Place

Where a menu appears.

| Key | Value | Meaning |
| --- | --- | --- |
| `at` | [At](#at) |  |
| `offset` | 2 × number | How far from there, in points to the right and down. |
| `by` | text | Which point of the menu goes there: "center", "top", "bottom", "left", "right", "top-left", and so on. |
| `of` | text | For "monitor": which one, by its name or its place from left to right. For "window" and "region": the program, like "blender.exe". |
| `region` | text | For "region": which part of the program's window, as its bridge names it. |
| `spot` | 2 × number | For "monitor", "window" and "region": where on it, as shares: [0.5, 0.5] is its center. |
| `leave-mouse` | yes or no | The mouse stays where it is, even if there isn't enough room for the menu around it. |
| `dim` | number | How much the menu that opened this one is dimmed, from 0 to 1. |

### At

- `monitor`
- `window`
- `region`
- `mouse`: At the mouse.
- `caller`: Where the menu that opened it appeared.
- `opposite`: On the other side of that menu's center.
- `item`: Beside the item that opened it.

### Look

How a menu looks.

One of: text, object.

| Key | Value | Meaning |
| --- | --- | --- |
| `colors` | names with [Color](#color) | The colors that everything is drawn with, by their names. See `formats/look.md` for all of them. |
| `shape` | [Shape](#shape) | Rounding, borders, shadows and the like, by their names. |
| `fonts` | [Fonts](#fonts) |  |
| `parts` | names with object | Changes for one kind of control or part, by its name: {"progress": {"done": "#00ff00"}}. |
| `places` | names with object | Changes for one place, by its app and its name: {"explorer/contents": {"active-icon": "#ff0000"}}. |
| `background` | [Background](#background) | What is behind it. For menus. |

### Shape

| Key | Value | Meaning |
| --- | --- | --- |
| `round` | number | How round corners are, in points. |
| `border` | number | How thick borders are, in points. |
| `bevel` | number | How far raised things stand out: 0 is flat, 1 is a lot. |
| `glow` | number | How strongly lit things glow, from 0 to 1. |
| `shadow` | number | How dark shadows are, from 0 to 1. |
| `solid` | number | How see-through surfaces are: 1 is not at all. |
| `room` | number | How much room there is around things: 1 is normal. |
| `tint` | number | How strongly tags and groups are tinted with their colors, from 0 to 1. |

### Fonts

Fonts are written with their name, thickness and size: "Segoe UI Semibold 16". Several names, separated by commas, are tried in this order.

| Key | Value | Meaning |
| --- | --- | --- |
| `text` | text |  |
| `title` | text |  |
| `mono` | text | For code. |
| `small` | text |  |

### Background

What is behind a menu.

| Key | Value | Meaning |
| --- | --- | --- |
| `color` | [Color](#color) |  |
| `picture` | text | A picture file, or "screen" for what was on the screen. |
| `blur` | number | How blurred it is, in points. |
| `dark` | number | How dark it is made, from 0 to 1. |
| `covers` | [Covers](#covers) | It covers this much. |

### Covers

One of: `menu`, `monitor`, `screen`.
