# Stak (`stak/1`)

Text in boxes that belong together, one line per block, read from top to bottom. As `_.stak` it describes the folder that it lies in.

- Files: `name.stak`, `name.ext.stak`, `_.stak`
- Used by: Stax, Idex
- Kind: one JSON object per line (JSONL); the first line describes the file
- JSON Schema: [first line](schemas/stak-1.head.schema.json), [other lines](schemas/stak-1.line.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`Trip report.stak`](examples/Trip%20report.stak)

```json
{"umodo":"stak/1","title":"Trip report","about":"One block per line, in reading order. Lines after a box belong to it.","theme":"headings","fonts":{"text":"Segoe UI 11","title":"Segoe UI Semibold 16"}}
{"text":"Lisbon and Porto, in three weeks."}
{"box":"Costs","id":"c7k2","level":1,"infos":{"total":{"amount":1250,"unit":"EUR"},"rating":4},"tags":["travel/2026"]}
{"text":["It cost ",{"bold":"a third more"}," than planned, mostly for ",{"link":"travel","part":"box=t5m8"},":"]}
{"panes":{"row":["a","b"],"widths":[0.6,0.4]}}
{"embed":"Costs by month","slot":"a","file":"budget.xlsx","part":"sheet=Costs","height":320}
{"embed":"Chart","slot":"b","file":"costs-chart.png"}
{"text":"The rest was hotels."}
{"bullet":"Flights went up most","level":1}
{"bullet":["Hotels, ",{"italic":"if booked early"},", did not"],"level":1}
{"text":["Paid back: ",{"checkbox":true,"name":"paid"}]}
{"box":"Timeline","id":"t5m8","level":2}
{"embed":"Timeline","file":"Timeline.draw"}
{"table":[["From","To","Hours"],["Lisbon","Porto","3.2"],["Porto","Lisbon","2.9"]],"header":true}
{"box":"Photos","id":"p2x9","level":1}
{"embed":"The best ones","ui":{"area":"Contents","app":"Explorer","part":"main","link":"photos","opens":"Photos","state":{"find":"@picture rating:>3","as":"cards"}},"height":400}
{"metal":{"row":[{"slider":160,"name":"size","title":"Size","min":80,"max":400,"step":20,"unit":"px"},{"button":"Copy to the album","icon":"copy","does":"copy-to-album.py"}]}}
{"wire":"p2x9.size","to":"p2x9.photos.size"}
```

## Keys of the first line

### PageHead

The first line of a boxy or a stak.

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
| `theme` | text | The theme of this page, by its name or its .ulook file. |
| `fonts` | [Fonts](#fonts) |  |
| `boxes` | [TilesOfstring](#tilesofstring) | How the boxes lie on the page, by their ids, if not simply below each other: {"beside": ["b1", {"stacked": ["b2", "b3"]}]}. |
| `width` | number | How wide the page is, in points. Without it, as wide as the area that shows it. |
| `hides` | list of text | Files in its folder that it doesn't show, such as notes that were converted to boxes. |
| `seq` | whole number | The number of its last change in its history. |

### Fonts

Fonts are written with their name, thickness and size: "Segoe UI Semibold 16". Several names, separated by commas, are tried in this order.

| Key | Value | Meaning |
| --- | --- | --- |
| `text` | text |  |
| `title` | text |  |
| `mono` | text | For code. |
| `small` | text |  |

### TilesOfstring

How things lie: {"row": […]} and {"column": […]} for the slots of one pane, {"beside": […]} and {"stacked": […]} for panes. Anything else is a slot.

One of: [Row](#row), [Column](#column), [Beside](#beside), [Stacked](#stacked), text.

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
| `row` (needed) | list of [TilesOfstring](#tilesofstring) | From left to right. |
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
| `column` (needed) | list of [TilesOfstring](#tilesofstring) | From top to bottom. |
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
| `beside` (needed) | list of [TilesOfstring](#tilesofstring) | From left to right. |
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
| `stacked` (needed) | list of [TilesOfstring](#tilesofstring) | From top to bottom. |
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

## Keys of the other lines

| Key | Value | Meaning |
| --- | --- | --- |
| `box` | [Rich](#rich) | A box begins here. Its value is its title, "" if it has none. |
| `text` | [Rich](#rich) | A paragraph. |
| `bullet` | [Rich](#rich) | A point of a list. |
| `numbered` | [Rich](#rich) | A point of a numbered list. The numbers are counted, not written. |
| `quote` | [Rich](#rich) | Something that somebody else said or wrote. |
| `code` | text | Code, with its line breaks. |
| `table` | list of list of [Rich](#rich) | A small table: rows of cells. |
| `divider` | yes or no | A line across. |
| `metal` | [TilesOfPart](#tilesofpart) | Controls and other default metal. |
| `panes` | [TilesOfSlot](#tilesofslot) | Splits the box into slots, by their names: {"row": ["a", "b"]}. The lines after it say which slot they are in. |
| `embed` | text | A file, a picture, a table or a part of an app that is shown here. Its value is its title. |
| `wire` | text | What flows between two parts on this page: the output, like "c7k2.selection". |
| `empty` | yes or no | An empty slot, to keep its place. |
| `id` | text | Boxes: its name in this file, four or more small letters and digits. Only boxes have one. If it is missing, Umodo fills it in. |
| `level` | whole number | Boxes: how deep it lies in the tree, from 1. Bullets and numbered points: how far they are indented, from 1. |
| `slot` | text | The slot that this line is in. |
| `fold` | [Fold](#fold) | Boxes: folded away when the page opens. |
| `theme` | text | Boxes: a theme of its own. |
| `tint` | number | Boxes: a hue from 0 to 360 that tints it. |
| `file` | [Link](#link) | Embeds: the file, from the folder of this one, or an object that helps to find it again. |
| `folder` | text |  |
| `item` | text | Embeds: an item of Umodex, by its ID. |
| `web` | text | Embeds: a page on the web. |
| `part` | text | Embeds: which part of it is shown: a sheet, a page, a heading, a time. |
| `ui` | [Area](#area) | Embeds: a part of an app, as it was left. |
| `height` | number | How high it is, in points. Without it, as high as what is in it. |
| `width` | number | How wide it is, in points. |
| `fit` | [Fit](#fit) | Embeds: how a picture fills its place. |
| `peek` | yes or no | Embeds: only to look at. |
| `language` | text | Code: the language, like "rust". |
| `header` | yes or no | Tables: the first row holds the titles of the columns. |
| `widths` | list of number | Tables: the share of the width that each column gets. |
| `by` | text | Quotes: who said it. |
| `start` | whole number | Numbered points: the number that the list begins with. |
| `to` | text | Wires: the input that it goes to, like "t5m8.search". |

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

### TilesOfSlot

How things lie: {"row": […]} and {"column": […]} for the slots of one pane, {"beside": […]} and {"stacked": […]} for panes. Anything else is a slot.

One of: [Row2](#row2), [Column2](#column2), [Beside2](#beside2), [Stacked2](#stacked2), [Slot](#slot).

| Key | Value | Meaning |
| --- | --- | --- |
| `row` | any |  |
| `column` | any |  |
| `beside` | any |  |
| `stacked` | any |  |

### Slot

The name of a slot. {} is one without a name, which stays empty.

One of: text, [NoSlot](#noslot).

### NoSlot

### Row2

Slots of one pane, next to each other. They are as wide as each other, unless something else is said.

| Key | Value | Meaning |
| --- | --- | --- |
| `row` (needed) | list of [TilesOfSlot](#tilesofslot) | From left to right. |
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
| `column` (needed) | list of [TilesOfSlot](#tilesofslot) | From top to bottom. |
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
| `beside` (needed) | list of [TilesOfSlot](#tilesofslot) | From left to right. |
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
| `stacked` (needed) | list of [TilesOfSlot](#tilesofslot) | From top to bottom. |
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

### Fit

- `whole`: All of it is seen.
- `fill`: It fills its place, and what doesn't fit is cut off.
- `actual`: As large as it is.
