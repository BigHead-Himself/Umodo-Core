# Umodex log (`store/1`)

What was said about items on one device in one month, one line per act. The items are made from all such logs together.

- Files: `umodex/<device>/<year>-<month>.jsonl`
- Used by: Umodex
- Kind: one JSON object per line (JSONL); the first line describes the file
- JSON Schema: [first line](schemas/store-1.head.schema.json), [other lines](schemas/store-1.line.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`pc-main 2026-12.jsonl`](examples/pc-main%202026-12.jsonl)

```json
{"umodo":"store/1","device":"pc-main"}
{"time":"2026-12-26T09:12:03.250001Z","by":"user","item":"0193f2a0-7c1e-7b3a-9d55-2f1e8c0a4b6d","is":"song","set":{"title":"Sinnerman"},"of":{"file":"C:/Music/Nina Simone/Pastel Blues (1965)/10 - Sinnerman.flac","ids":["ntfs:60ce708e9c336bbd:5000000012ab4"],"size":61203441,"quick":"qf1:3f9a0c55d17e2b8461d0e7ca9b542f08","created":"2024-03-02T18:20:11Z"}}
{"time":"2026-12-26T09:12:07.918334Z","by":"user","item":"0193f2a0-7c1e-7b3a-9d55-2f1e8c0a4b6d","set":{"rating":5},"add":{"tag":["live","1965"]}}
{"time":"2026-12-26T09:13:00.000127Z","by":"app:curator","item":"0193f2a0-7c1e-7b3a-9d55-2f1e8c0a4b6d","drop":{"tag":["live"]},"ties":{"parent":["0193f2a0-9b20-7c44-8a10-5d6e7f809a1b"]}}
```

## Keys of the first line

| Key | Value | Meaning |
| --- | --- | --- |
| `device` | text | The device that writes this log. No other one ever does. |

## Keys of the other lines

| Key | Value | Meaning |
| --- | --- | --- |
| `time` (needed) | text | When, to the microsecond. Never the same twice on a device, and never earlier than what it had already seen. |
| `item` | text | The item, by its ID. Only an act that has `moved` doesn't need one. |
| `by` | text | Who: "user", "app:curator", "agent:claude", "rule:music", "import:lastfm". |
| `is` | text | The item is of this kind from now on. |
| `set` | [Infos](#infos) | Replaces the values of these keys. |
| `add` | [Infos](#infos) | Adds values to these keys. |
| `drop` | [Infos](#infos) | Takes these values away. true takes away all of a key's. |
| `of` | [Target](#target) | What the item is a file, folder or page of, or that it was found somewhere else. |
| `ties` | object | Connects it with other items: {"parent": ["0193…"], "copy-of": ["0193…"]}. |
| `unties` | object | Takes connections away. |
| `gone` | yes or no | It is deleted. A later act brings it back. |
| `same-as` | text | It is the same as this other item. Of the two, the older ID counts from now on, for all that was said about either. "" takes that back. |
| `in` | text | The act was made in this app, or by this session of an agent. |
| `moved` | [Moved](#moved) | On this device, a folder has another place now, with everything in it. So one line is enough for thousands of files. |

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

### Moved

From where to where a folder was moved, as whole paths.

| Key | Value | Meaning |
| --- | --- | --- |
| `from` (needed) | text |  |
| `to` (needed) | text |  |
