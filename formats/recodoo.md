# Recodoo (`recodoo/1`)

A recording that an AI works from: which stretch of which tracks it keeps, the recordings beside it, the task and what came of it.

- Files: `name.ext.recodoo`, `_.recodoo`
- Used by: Mindoo
- Kind: one JSON object
- JSON Schema: [schema](schemas/recodoo-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`_.recodoo`](examples/_.recodoo)

```json
{
  "umodo": "recodoo/1",
  "id": "recodoo-00012",
  "title": "Rounder corners in the menu editor",
  "from": "2026-12-26T09:12:03Z",
  "to": "2026-12-26T09:19:41Z",
  "tracks": [
    "pc-main/core/app.focus", "pc-main/core/keys", "pc-main/core/pointer", "pc-main/drawdoo/draw.op"
  ],
  "pauses": [["2026-12-26T09:15:00Z", "2026-12-26T09:15:22Z"]],
  "media": [
    {
      "file": "screen.mkv",
      "shows": "screen",
      "from": "2026-12-26T09:12:03.120Z",
      "length": 458.2,
      "area": [0, 0, 2560, 1440]
    },
    {
      "file": "voice.flac",
      "shows": "voice",
      "from": "2026-12-26T09:12:03.050Z",
      "length": 458.3,
      "words": "words.tcore"
    }
  ],
  "summary": "The corners of slots should be as round as the theme says, also while dragging.",
  "task": "recodoo-00012.md",
  "places": [{"folder": "C:/Work/Umodo-Core", "branch": "round-corners"}],
  "ai": [
    {"does": "write the task", "model": "claude-sonnet-5-6"},
    {"does": "do the task", "model": "claude-opus-5-6", "effort": "high"}
  ],
  "files": ["screenshots/001.png"],
  "commands": ["make issues"],
  "issues": ["https://example.org/issues/41"],
  "done": [{"commit": "3fa9c1d", "branch": "round-corners", "about": "Slots follow the theme's rounding"}]
}
```

## Keys

### Recording

A recording that is given to an AI (a recodoo), or made into a video (a showdoo). It keeps a stretch of the tracks that trakore records, and the recordings of the screen and the voice beside it.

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
| `from` (needed) | text | When it began. |
| `to` | text | Without it, it isn't over yet. |
| `id` | text |  |
| `tracks` | list of text | The tracks that are kept for it: "pc-main/core/app.focus". |
| `pauses` | list of 2 × text | When it was paused: from, to. |
| `media` | list of [Recorded](#recorded) | The recordings beside it. |
| `said` | text | What was said: a file, or the text. |
| `summary` | text | What it came to: a summary for people. |
| `task` | [Link](#link) | The task as an AI wrote it down, for one that is done in two steps. |
| `places` | list of [WorkPlace](#workplace) | The folders that it is about, with their branches. |
| `ai` | list of [Worker](#worker) | The AIs that work on it, in this order. |
| `files` | list of [Link](#link) | Files, pictures and pages that belong to it. |
| `commands` | list of text | Words that were said to the program rather than to the AI: "make issues". |
| `issues` | list of text | The issues that were filed for it. |
| `done` | list of [Done](#done) | What was done in the end: commits, branches, files. |
| `video` | object | For a showdoo: what the video is like. |

### Recorded

| Key | Value | Meaning |
| --- | --- | --- |
| `file` (needed) | [Link](#link) | The file. |
| `shows` (needed) | text | "screen", "voice", "camera", or the name of a monitor. |
| `from` | text | When its first moment was. |
| `length` | number | Its length in seconds. |
| `area` | 4 × number | The part of the screen: left, top, width, height. |
| `words` | [Link](#link) | The words, each with when it was said, in a track. |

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

### WorkPlace

| Key | Value | Meaning |
| --- | --- | --- |
| `folder` | text | Without it, only its name is known, as `title`. |
| `branch` | text |  |
| `web` | text | Its address on GitHub or elsewhere. |
| `title` | text |  |

### Worker

| Key | Value | Meaning |
| --- | --- | --- |
| `does` (needed) | text | What it does: "write the task", "do the task", or "write and do the task" for one that does both. |
| `model` | text |  |
| `effort` | text | How hard it thinks. |
| `account` | text |  |
| `session` | text | The conversation, by its id. |

### Done

| Key | Value | Meaning |
| --- | --- | --- |
| `commit` | text |  |
| `branch` | text |  |
| `file` | [Link](#link) |  |
| `web` | text |  |
| `about` | text |  |
