# Umodo's file formats

Every file of Umodo is JSON, or one JSON object per line where a file grows or holds many rows (JSONL). This page says what all of them share. Each type has a page of its own with examples and all its keys, and JSON Schemas for editors and other tools.

The pages, the schemas and the checks in the code are all made from the Rust types in [`crates/umodo-formats`](../crates/umodo-formats/src/types), so they can't say different things.

## Types

<!-- types: made by `cargo run -p umodo-formats --example formats -- docs` -->
| Type | Files | What it is |
| --- | --- | --- |
| [stak](stak.md) | `name.stak`, `name.ext.stak`, `_.stak` (lines) | Text in boxes that belong together, one line per block, read from top to bottom. As `_.stak` it describes the folder that it lies in. |
| [boxy](boxy.md) | `name.boxy`, `name.ext.boxy`, `_.boxy` (lines) | One box: text, files and parts of apps. As `budget.xlsx.boxy` it is what is written around that file, and as `_.boxy` what is around the files of its folder. |
| [ican](ican.md) | `_space/idex/_.ican` | Where the boxes of a space lie on its canvas, and the lines between them. There is one per space, `_space/idex/_.ican`. |
| [draw](draw.md) | `name.draw` | Objects drawn on a screen, a picture, a video or a canvas. It holds all that is needed to draw them, but the pictures and videos. |
| [track](track.md) | `name.ext.tcore`, `_.tcore` (lines) | What happened, one line per event. Beside a file, `plan.stak.tcore`, it is the history of that file; in the folder of a device it is what trakore recorded there. |
| [jinfo](jinfo.md) | `name.ext.jinfo`, `_.jinfo` | Infos about the file or folder that it is named after, and about many files at once. |
| [link](link.md) | `name.ext.ulink` | A link to a file, a folder or a page that still works after it was moved or renamed, on every system. |
| [seek](seek.md) | `name.seek` | A saved search: what is searched, which infos are shown, and how. |
| [got](got.md) | `name.got` (lines) | What a search found, one line per result. The first line says which search it was, and when. |
| [work](work.md) | `name.uwork` | How windows, apps, areas or panels are arranged, and what is open in them. |
| [menu](menu.md) | `name.umenu` | A menu: its slots, what they do, where it appears and how it looks. |
| [keys](keys.md) | `name.ukeys` | A set of hotkeys and hotstrings: the keys, what they run, and when they hold. |
| [when](when.md) | `name.uwhen` | Something that runs by itself when something else happens. |
| [doo](doo.md) | `code.py.udoo` | What the code file beside it takes, gives and is good for, so that it can be used as a node, in menus, as an effect and with hotkeys. |
| [doos](doos.md) | `name.udoos` | Doos that are wired together and used like one. |
| [look](look.md) | `name.ulook` | Colors, shapes and fonts. Only what is different from the theme that it starts from. |
| [cura](cura.md) | `name.cura` | An edit of pictures, video and sound: tracks of clips, with their effects, and the prompts that made them. The media stay as they are. |
| [kiip](kiip.md) | `name.kiip` | Parts of videos, music and podcasts that somebody picked, to be played one after the other. Others find the media through their ids on platforms and catalogs. |
| [recodoo](recodoo.md) | `name.ext.recodoo`, `_.recodoo` | A recording that an AI works from: which stretch of which tracks it keeps, the recordings beside it, the task and what came of it. |
| [showdoo](showdoo.md) | `name.ext.showdoo`, `_.showdoo` | A recording that is made into a video, described in the same way as a recodoo. |
| [auto](auto.md) | sent between programs | What an automenu sends each time that it runs: what it found, and if it wants, how that is shown and what it does. |
| [space](space.md) | `_space/id.json` | Says that the folder above is a space, and which one. |
| [package](package.md) | `manifest.json` | What an app, a plugin, a service or a bridge is, what it brings, and what it wants to be allowed to do. |
| [settings](settings.md) | `setup/settings/<app>/settings.json` | The settings of one app or plugin that are different from how they come. |
| [setup](setup.md) | `setup/setup.json` | The apps, plugins and bridges that a profile uses. |
| [main](main.md) | `umodo.json` | What this computer runs: its name, the versions, and where the profiles are. |
| [store](store.md) | `umodex/<device>/<year>-<month>.jsonl` (lines) | What was said about items on one device in one month, one line per act. The items are made from all such logs together. |
| [entries](entries.md) | `local/os-entries.jsonl` (lines) | Everything that Umodo wrote outside of its main folder, so that it can be taken away again. |
<!-- end -->

## What all files share

A file begins like this:

```json
{
  "umodo": "menu/1",
  "title": "Files",
  "about": "Opens beside the mouse in Explorer.",
  "icon": "folder",
  "tags": ["work/2026"],
  "infos": {"rating": 4},
  "share": {"by": "BigHead", "license": "MIT", "version": "1.2.0", "web": "https://example.org"}
}
```

Only `umodo` has to be there. In a file with one object per line, all of this is on the first line.

| Key | Meaning |
| --- | --- |
| `umodo` | The type of the file and the version of its meaning. Always the first key. A file that was renamed or sent as text is still recognized by it. |
| `title` | The name that people see. Without it, the file's own name. |
| `about` | A sentence or two for whoever reads the file, person or AI: what it is for, what to watch out for. JSON has no comments, so `about` can stand in almost every object, and is kept. |
| `needs` | What a program must know of to change this file without breaking it. One that doesn't know all of it only shows the file. |
| `icon` | An emoji, the name of one of Umodo's icons, or a picture file. |
| `tags` | Tags, without the `#`. `work/2026` is also found as `work`. |
| `infos` | Infos of the file: keys and values that Umodex finds and Explorer shows. Written as in a [jinfo](jinfo.md). |
| `share` | For files that are passed on: `by`, `version` (of the content), `license`, `web`, `from` (what it was made from). |

## Rules

1. **The first key of a thing says what it is.** `{"button": "Copy"}`, `{"hotkey": "Ctrl+G"}`, `{"file": "a.png"}`, `{"box": "Costs"}`. Its value is the thing's name or content. The other keys say more about it.
2. **The same word means the same thing everywhere**, also in the search bar: `title`, `about`, `file`, `item`, `infos`, `does`, `when`, `with`, `row`, `column`. Keys are plain English, in small letters, with hyphens.
3. **Only what is different from the usual is written.** A key that is missing means the usual. `null` isn't written.
4. **Unknown keys, words and lines are kept.** A program that changes a file leaves everything alone that it doesn't know. So old and new versions of Umodo, and plugins, can work on the same file.
5. **A plugin's keys have its name and a colon**: `"mindoo:from": "recodoo-12"`. Keys without a colon belong to Umodo.
6. **The version only goes up when old files would mean something else.** New keys don't raise it. A program opens files of older versions by bringing them up to date, and keeps a copy of the old one in `_saves` when it saves. Files of newer versions are only shown.
7. **One wrong part doesn't spoil the rest.** What can't be read stays in the file, is reported with its line, and everything else opens. In files with one object per line, a bad line loses only itself. A bracket, a quote or a comma that is missing somewhere, or one too many, is put right: how the lines are indented says where it belongs, and what fits the type of the file.
8. **Things that others speak of have an `id`**: four or more small letters and digits, unique in the file, chosen at random, so that things added on two devices don't get the same one. Whoever writes a file by hand can leave it out; Umodo fills it in.

## Values

Wherever a value is asked for, such as in `infos`, it can be:

| Written as | What it is |
| --- | --- |
| `"Rome"`, `4.5`, `true` | A text, a number, yes or no |
| `["Rome", "Florence"]` | Several values |
| `"2026-07-15"`, `"2026-07"`, `"2026-07-15T18:30"`, `"2026-07-15T16:30:00Z"` | A time, as exact as it is written. Without a zone, it is that time wherever one is |
| `{"from": "2026-07-15", "to": "2026-07-23"}` | A stretch of time, or a range of numbers |
| `{"duration": "1h30m"}` | How long: `us`, `ms`, `s`, `m`, `h`, `d`, `w`, `mo`, `y`. Where it is known that an info says how long, a number is so many seconds |
| `{"amount": 1250, "unit": "EUR"}` | A number with its unit |
| `"#ff8800"`, `"#ff880080"` | A color, and one that is half see-through |
| `{"file": "../Album/pic23.png"}`, `{"folder": "…"}`, `{"web": "https://…"}` | Something on disk or on the web |
| `{"item": "0193f2a0-…"}` | An item of Umodex |
| `{"value": 4, "by": "me", "infos": {…}}` | A value that has infos itself |
| `{"text": "2026"}`, `{"number": 5}`, `{"time": "…"}`, `{"color": "…"}`, `{"json": …}` | For the rare case that a value would otherwise be taken for something else |

Tracks count time in whole microseconds since 1970 (UTC), as numbers, because they hold millions of them.

## Addresses

Paths are written with `/` on every system.

| Written as | What it is |
| --- | --- |
| `picture.png`, `../Album/pic23.png` | From the folder of the file that says it |
| `C:/Music/a.flac`, `/home/me/a.flac` | A whole path. It only works on one device |
| `documents:/Report/a.stak` | From a known folder: `home`, `desktop`, `documents`, `downloads`, `music`, `pictures`, `videos`, `shared` (on phones), `space` (the space that the file is in), `profile`, `umodo` |
| `volume:9C33-6BBD/Photos/a.jpg` | On a certain disk, by its number, whatever letter or place it has now |
| `item:0193f2a0-…` | An item of Umodex |
| `https://…` | On the web |

`part` says which part of a file is meant: `page=3`, `sheet=Costs`, `title=Costs` (a title in the text), `box=c7k2`, `t=10,20` (seconds), `xywh=percent:10,10,50,50` (left, top, width, height). It is a key of its own, never behind a `#` in the path, because `#` can be part of a file's name.

A file that must be found again after it was moved is written as an object with everything that helps: see [link](link.md). The same keys can stand wherever a file is named.

## Hotkeys

`Ctrl+Shift+G`, `CapsLock+D`, `LAlt+LMouse`: the keys that are held, then the one that is pressed. Any key can be held. A letter is the key that types it; `[KeyG]` is the key in that place, whatever is printed on it. All other keys have names:

- `Ctrl`, `Shift`, `Alt`, `Win` (on a Mac: Option is `Alt`, Command is `Win`), or only the left or the right one: `LCtrl`, `RCtrl`, `LShift`, `RShift`, `LAlt`, `RAlt`, `LWin`, `RWin`; `Fn`
- `Space`, `Enter`, `Esc`, `Tab`, `Backspace`, `Delete`, `Insert`, `Home`, `End`, `PageUp`, `PageDown`, `Up`, `Down`, `Left`, `Right`
- `CapsLock`, `NumLock`, `ScrollLock`, `PrintScreen`, `Pause`, `Menu`, `F1` to `F24`, `Plus` (the sign +)
- The number block: `Num0` to `Num9`, `NumAdd`, `NumSubtract`, `NumMultiply`, `NumDivide`, `NumDot`, `NumEnter`
- The mouse: `LMouse`, `RMouse`, `MMouse`, `Mouse4`, `Mouse5`, `WheelUp`, `WheelDown`, `WheelLeft`, `WheelRight`
- `VolumeUp`, `VolumeDown`, `Mute`, `PlayPause`, `NextTrack`, `PreviousTrack`, `StopTrack`, `BrowserBack`, `BrowserForward`, `BrightnessUp`, `BrightnessDown`
- Places: `[KeyA]` to `[KeyZ]`, `[Digit0]` to `[Digit9]`, `[Backquote]`, `[Minus]`, `[Equal]`, `[BracketLeft]`, `[BracketRight]`, `[Backslash]`, `[Semicolon]`, `[Quote]`, `[Comma]`, `[Period]`, `[Slash]`, `[IntlBackslash]`, `[IntlRo]`, `[IntlYen]`, `[KanaMode]`, `[Convert]`, `[NonConvert]`

## How things lie

Menus, boxes, panels and windows use the same four words, two for slots and two for panes:

```json
{"beside": [{"column": [{"button": "Copy"}, {"button": "Paste"}]}, {"row": [{}, {}]}, {"button": "More"}], "widths": [0.5, 0.3, 0.2]}
```

- **`row` and `column` are panes.** They hold slots next to or on top of each other, and never another pane.
- **`beside` and `stacked` hold panes** next to or on top of each other, and can hold each other.
- **Anything else is a slot**, and `{}` is an empty one. A slot that isn't in a `row` or a `column` has a pane to itself, like More above.

What lies in what:

| In | Lie | A slot holds |
| --- | --- | --- |
| a [menu](menu.md), a [doo](doo.md), a plugin's panel | panes | one control, text or picture |
| a radial [menu](menu.md) | steps, rays, heads or curves, each of them one `row` or a single slot | the same |
| a box, in a [stak](stak.md) or a [boxy](boxy.md) | panes. The line `panes` names their slots, and the lines after it say in which slot they are | text of any length, or one embed, or one control |
| a [page](stak.md) of boxes, in `boxes` | boxes, only `beside` each other and `stacked` | |
| a [window](work.md), in `apps`, and an app, in `areas` | apps and areas, only `beside` each other and `stacked` | |

How large they are is only written if somebody has set it:

- `widths` are the shares of a `row` or a `beside`. Without them, all are as wide as each other. `"sizes": "fit"` makes each slot of a row as wide as what is in it.
- Menus and boxes are as high as what is in them, and so are the panes in them. A slot that was made higher has a `height`, in points. `"sizes": "even"` makes all slots of a column as high as the highest. Only a window has a height to divide, so only there `stacked` has `heights`.

If somebody has written a pane into a `row` or a `column`, Umodo reads it as what it can only mean, `beside` or `stacked`, and writes it like that the next time.

## Searches and formulas

The text of a search is the same in the search bar, in a [seek](seek.md), in triggers and in filters. How it is written: [search.md](search.md).

## Items

Umodex knows files, folders, web pages, parts of files, and things that are none of these, such as an artist or a task. Each of them that somebody has said something about is an item, and has an ID. What is known of it comes from four places and is put together:

1. the logs of all devices: what people, apps and agents have said in Umodo, one act per line ([store](store.md))
2. a [jinfo](jinfo.md), beside the file or for many files at once
3. the title, the tags and the infos at the beginning of Umodo's own files
4. what stands in files of other programs, if somebody has told Umodex to look into them:

| Files | Infos |
| --- | --- |
| sound (`mp3`, `flac`, `m4a`, `ogg`, `opus`, `wav`, …) | `title`, `artist`, `album`, `album-artist`, `composer`, `genre`, `year`, `track`, `disc`, `comment`, `length`, `bitrate`, `sample-rate`, `channels` |
| pictures (`jpg`, `png`, `webp`, `gif`, `heic`, `tif`, `psd`, `exr`, …) | `width`, `height`, `taken`, `camera` |
| films (`mp4`, `mkv`, `webm`, `mov`, `avi`, …) | `width`, `height`, `length`, `title`, `taken` |
| notes (`md`) | `tag`, `titles` (the headings; `Umodo Apps; Core Apps` is "Core Apps" below "Umodo Apps"), `links-to` (the notes and files that they link to), and their properties |

- **Of two that say something different, the later one holds.** What stands in a file counts as said when that file was last written. Values that were added, like tags, come together from everywhere. What a file no longer says is gone, and what the logs say shows again.
- **What stands in a song, a picture or a film only holds where nobody has said anything else.** A title that somebody has given a song counts more than the one in the file, however old it is. Notes are written by hand, so what stands in them counts as said when they were last written.
- **An item is mainly of one kind**, `is`. More of them are values of its info `kind`: `"add": {"kind": ["memory"]}`. It is found by each of them.
- **A part of a file can be an item of its own**: a page, a stretch of a film, a box. It has the path of the file, and `part`. The file is its parent, without anybody having to say so.
- **The same thing can have become an item on two devices**, with two IDs. `same-as` makes one of them: the older ID stays, and what was said about either holds for it. Umodex does that by itself where the content and the name of a file leave no doubt.
- **An item goes with its file** when that is renamed or moved, also together with its folder: the disk has a number for each file, and that stays the same. When a program saves the file by writing a new one in its place, the item stays at that place. Many programs move the old file aside first, so what comes to a place that was left less than two seconds ago is what was there. A copy that somebody has made to another disk, or brought back from a backup, is known by its name and size, and then by its content.
- **An item stays when its file doesn't.** If the file was deleted, or is only on another device, the item is still there with the last path that is known, and gets its file back when that turns up again.

## How Umodo writes files

- UTF-8, lines end with `\n`, two spaces per level. What fits on a line of 110 letters stays on one, so that a thing can be read at a glance and a change shows as one line.
- A new file is written beside the old one and then takes its place, so nobody ever sees half a file.
- If somebody else saved the file meanwhile, both changes are joined: by the steps, if the file has a [history](#histories), or else by comparing. Things in lists are matched by their `id`, or else by their first key and its value.
- Files from people and AIs may have comments, a comma too many, single quotes, `\` in paths, words without quotes, or a bracket or a quote missing anywhere. They are read, and written tidily the next time. If something had to be guessed for that, or a comment was dropped, a copy of the file as it was goes to `_saves` beside it.
- A file that another program is just writing is only read when it is whole.

## Histories

What was done to a file lies beside it: `plan.stak.tcore`, a [track](track.md) with one line per step. Umodo writes it.

- **Whoever changes a file by hand, person or AI, leaves its history alone.** The next time that Umodo opens or saves the file, it notes what is different as a step (`"by": "unknown"`), which can be taken back like any other. A file that has no history yet gets a first step that says what is there (`"did": "found"`).
- A step holds only what changed: the keys of a thing, with what they were and what they are now, or the thing that was added, removed or moved. So it can be taken back although others have changed the file since.
- A program writes the step first and the file after it. The file's `seq` is the number of the last step that is in it. If a crash comes between the two, the step is done again when the file is opened.
- If several have changed a file at the same time, all their steps count as done one after the other, in the order of their times (then of `by`, `did` and `note`). Of two that changed the same, the later one counts. So everybody who has the same steps has the same file. Where a step came out otherwise than it was meant, `changes` says what came of it, and `meant` what was meant.

Programs also note down what happens on a device: which program was in front, what was drawn. Which kinds there are, and what their values hold: [kinds.md](kinds.md).
