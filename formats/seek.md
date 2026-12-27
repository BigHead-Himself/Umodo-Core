# Search (`seek/1`)

A saved search: what is searched, which infos are shown, and how.

- Files: `name.seek`
- Used by: Explorer
- Kind: one JSON object
- JSON Schema: [schema](schemas/seek-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`Best songs.seek`](examples/Best%20songs.seek)

```json
{
  "umodo": "seek/1",
  "title": "Best songs",
  "icon": "🎵",
  "search": {
    "find": "@song rating:>4 #!live",
    "in": ["C:/Music", "tags"],
    "filters": [
      {"filter": "This year", "find": "date:this-year", "on": true},
      {"filter": "Long ones", "find": "length:>6m"}
    ]
  },
  "show": [
    "rating",
    {"info": "p.album.p.artist", "title": "Artist", "place": "beside"},
    {"info": "=plays / days(age(added))", "title": "Plays per day", "width": 120}
  ],
  "view": {"as": "table", "sort": ["rating desc", "title"], "group": ["album"]},
  "word": "best",
  "hotkey": "CapsLock+B"
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `search` | [Search](#search) |  |
| `show` | list of [Show](#show) | Which infos are shown of what is found, in this order. |
| `view` | [View](#view) |  |
| `ui` | [TilesOfArea](#tilesofarea) | Explorer's arrangement: its panels, their sections, and other areas beside it. |
| `word` | text | A word that stands for this search in the search bar. |
| `hotkey` | text |  |

### Search

What is searched.

| Key | Value | Meaning |
| --- | --- | --- |
| `find` | text | The search, written as in the search bar: "@song rating:>4 #live". |
| `in` | list of text | Where: folders, drives, "tags", "contexts". Without it, everywhere. |
| `filters` | list of [Filter](#filter) | Buttons beside the search that narrow it. |
| `limit` | whole number | The most results. |

### Filter

A button that narrows a search.

| Key | Value | Meaning |
| --- | --- | --- |
| `filter` (needed) | text | Its name. |
| `find` | text | What it adds to the search. |
| `in` | text | Where it goes to. |
| `icon` | text |  |
| `hotkey` | text |  |
| `on` | yes or no | Switched on. |

### Show

An info that is shown: its path ("rating", "p.album.p.artist"), a formula ("=size / length"), or an object that says more.

One of: text, [ShowMore](#showmore).

### ShowMore

An info that is shown.

| Key | Value | Meaning |
| --- | --- | --- |
| `info` (needed) | text | Its path or its formula. |
| `title` | text | The name to show. |
| `place` | [Place](#place) | Where it stands. |
| `width` | number | How wide its column is, in points. |
| `longest` | whole number | The longest text, in letters. |

### Place

- `column`
- `beside`: Right of the item's name.
- `edge`: At the right edge of the item.
- `bar`: In a bar along the bottom of the item.

### View

How what was found is shown.

| Key | Value | Meaning |
| --- | --- | --- |
| `as` | [ViewKind](#viewkind) |  |
| `size` | number | How large the pictures are, in points. |
| `picture` | text | The info that gives the picture. Without it, the file's own preview. |
| `sort` | list of text | The order: ["rating desc", "title"]. Without "desc", from the smallest up. |
| `group` | list of text | Grouped by these infos, the outermost first: ["genre", "date by year"]. "by" puts values together in steps: a number, a size, "day", "week", "month", "quarter", "year", "15 minutes", "letter". |
| `split` | text | Split by this info into tabs or pages. |
| `into` | [Into](#into) |  |
| `longest` | whole number | The longest text of an info, in letters. Longer ones are cut. |
| `levels` | list of text | For "tree": the infos that make its levels. |
| `table` | yes or no | For "tree": a table beside it. |
| `rows` | yes or no | For "bricks": rows of the same height, instead of columns of the same width. |
| `custom` | [TilesOfPart](#tilesofpart) | For "custom": what each item looks like. |
| `x` | text | For graphs: the info along the bottom. |
| `y` | list of text | For graphs: one info or more upwards. |
| `color` | text | For graphs: the info that decides the color. |
| `dot` | text | For graphs: the info that decides the size of a bubble, a dot or a tile. |
| `together` | [Together](#together) | For graphs: how several lines, bars or pies stand together. |
| `own-ranges` | yes or no | For graphs: each is drawn over its own range, so that all fill the height. |
| `sideways` | yes or no | For bars and lines: lying down. |
| `labels` | list of text | The infos named on the graph. |

### ViewKind

- `icons`
- `list`
- `cards`
- `tiles`
- `bricks`
- `table`
- `tree`
- `custom`
- `lines`
- `bars`
- `bubbles`
- `treemap`
- `pie`
- `heat-map`: Rows and columns of colored fields.
- `nodes`: Items as dots, with lines between those that belong together.

### Into

One of: `tabs`, `pages`.

### TilesOfPart

How things lie: {"row": […]} and {"column": […]} for the slots of one pane, {"beside": […]} and {"stacked": […]} for panes. Anything else is a slot.

One of: [Row](#row), [Column](#column), [Beside](#beside), [Stacked](#stacked), [Part](#part).

| Key | Value | Meaning |
| --- | --- | --- |
| `row` | any |  |
| `column` | any |  |
| `beside` | any |  |
| `stacked` | any |  |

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

### Side

One of: `right`, `left`, `up`, `down`.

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

### Together

- `side-by-side`
- `stacked`
- `overlaid`
- `shares`: Each stack makes up 100 %.
- `apart`: A graph for each.

### TilesOfArea

How things lie: {"row": […]} and {"column": […]} for the slots of one pane, {"beside": […]} and {"stacked": […]} for panes. Anything else is a slot.

One of: [Row2](#row2), [Column2](#column2), [Beside2](#beside2), [Stacked2](#stacked2), [Area](#area).

| Key | Value | Meaning |
| --- | --- | --- |
| `row` | any |  |
| `column` | any |  |
| `beside` | any |  |
| `stacked` | any |  |

### Area

An inner area: a part of an app that fills a slot. {} is an empty one, which offers the areas to choose from.

| Key | Value | Meaning |
| --- | --- | --- |
| `area` | text | Its name: "Contents", "Canvas", "Page". |
| `app` | text | The app that it comes from, if the pane around it doesn't say so. |
| `part` | text | The part of it that fills it, with the rest hidden: "main", or a section of a panel, "left/Info Selector". |
| `opens` | [Link](#link) | The file, folder or item that it shows. |
| `tabs` | list of [Link](#link) | Its tabs, each with what it shows. |
| `tab` | whole number |  |
| `panels` | names with [Panel](#panel) | Its panels, by their edges. |
| `link` | text | Areas and panels with the same word here follow each other: what is chosen in one shows in the others. |
| `state` | object | What else the app needs to open it as it was: the search that was typed, the zoom, the scroll. |
| `metal` | [TilesOfPart](#tilesofpart) | Lines of default metal instead of an app's area. |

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

### Panel

A panel at an edge.

| Key | Value | Meaning |
| --- | --- | --- |
| `app` | text | The panel's app and area, for a panel that is saved alone. |
| `area` | text |  |
| `side` | [Edge](#edge) | "left", "right", "top" or "bottom", for a panel that is saved alone. |
| `closed` | yes or no | Folded away. |
| `size` | number | How wide it is, or how high, in points. |
| `tab` | text | Which of its tabs is open, by its name. |
| `sections` | list of [Section](#section) | Its sections, from the first to the last. |

### Edge

One of: `left`, `right`, `top`, `bottom`.

### Section

A section of a panel.

| Key | Value | Meaning |
| --- | --- | --- |
| `section` (needed) | text | Its name: "Info Selector". |
| `app` | text | The app or plugin that it comes from, if not from the area's own. |
| `closed` | yes or no |  |
| `size` | number | How high it is, in points. |
| `link` | text |  |
| `state` | object |  |

### Row2

Slots of one pane, next to each other. They are as wide as each other, unless something else is said.

| Key | Value | Meaning |
| --- | --- | --- |
| `row` (needed) | list of [TilesOfArea](#tilesofarea) | From left to right. |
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

### Column2

Slots of one pane, on top of each other. Each is as high as what is in it, unless something else is said.

| Key | Value | Meaning |
| --- | --- | --- |
| `column` (needed) | list of [TilesOfArea](#tilesofarea) | From top to bottom. |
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

### Beside2

Panes next to each other.

| Key | Value | Meaning |
| --- | --- | --- |
| `beside` (needed) | list of [TilesOfArea](#tilesofarea) | From left to right. |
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

### Stacked2

Panes on top of each other.

| Key | Value | Meaning |
| --- | --- | --- |
| `stacked` (needed) | list of [TilesOfArea](#tilesofarea) | From top to bottom. |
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
