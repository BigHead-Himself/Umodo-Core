# Track (`track/1`)

What happened, one line per event. Beside a file, `plan.stak.tcore`, it is the history of that file; in the folder of a device it is what trakore recorded there.

- Files: `name.ext.tcore`, `_.tcore`
- Used by: trakore
- Kind: one JSON object per line (JSONL); the first line describes the file
- JSON Schema: [first line](schemas/track-1.head.schema.json), [other lines](schemas/track-1.line.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`2026-12.jsonl`](examples/2026-12.jsonl)

```json
{"umodo":"track/1","track":"pc-main/core/app.focus","kind":"app.focus/1","shape":"state","precision-us":1000,"source":{"app":"umodo","version":"1.5.0"}}
{"t":1798276323000000,"v":{"app":"blender.exe","title":"scene.blend"}}
{"t":1798276391250000,"v":{"app":"chrome.exe","title":"Porto - Maps","url":"https://example.org/maps"}}
{"t":1798276800000000,"v":null}
```

[`Timeline.draw.tcore`](examples/Timeline.draw.tcore)

```json
{"umodo":"track/1","item":"Timeline.draw","kinds":{"draw.op":1}}
{"t":1798276323000000,"seq":8,"k":"draw.op","by":"user","did":"drew","note":"drew arrow-4","changes":[{"id":"q8r1","added":{"object":"arrow","id":"q8r1","name":"arrow-4","arrow":true,"points":[[430,110],[430,180]],"color":"#ffffff","width":3},"place":{"list":"objects","after":"m2p7"}}],"path":[[430,110,-96],[430,140,-55],[430,180,0]]}
{"t":1798276330500000,"seq":9,"k":"draw.op","by":"agent:claude","did":"renamed","note":"renamed arrow-4 to the train","changes":[{"id":"q8r1","was":{"name":"arrow-4","named":null},"now":{"name":"the train","named":true}}]}
```

## Keys of the first line

| Key | Value | Meaning |
| --- | --- | --- |
| `track` | text | For a track of a device: the device, what recorded it, and what it is: "pc-main/core/app.focus". |
| `item` | text | For a history: the file that it belongs to. If the history lies beside a file that is called otherwise, it belongs to that one. |
| `kind` | text | What the values are, and the version of their meaning: "app.focus/1". |
| `kinds` | object | The same for a file with several kinds: {"draw.op": 1}. |
| `shape` | [Shape](#shape) |  |
| `precision-us` | whole number | How exact the times are, in microseconds. |
| `unit` | text | The unit of the values, as UCUM writes it: "/min", "kg", "By/s". |
| `source` | object | What measured it: its `app` with its `version`, or its `maker` and `model`. |
| `pinned-by` | list of text | Why these records are kept: "recodoo-00012". |

### Shape

- `state`: A value that holds until the next one.
- `span`: Something with a beginning and an end.
- `sample`: A value that was measured at a moment.
- `event`: Something that happened at a moment.

## Keys of the other lines

| Key | Value | Meaning |
| --- | --- | --- |
| `t` (needed) | [Moment](#moment) | When: microseconds since 1970 (UTC). For things that last, when it began. |
| `d` | whole number | How long it lasted, in microseconds. |
| `v` | any | The value. For several at once, with `step`: a list of them. |
| `step` | whole number | The time between the values of a list, in microseconds. |
| `k` | text | The kind, in a file with several. |
| `seq` | whole number | Its number in this file, from 1. |
| `by` | text | Who: "user", "app:drawdoo", "agent:claude", "rule:work", "import:fit". |
| `of` | text | What it is about, if that isn't the whole file: a time span, an item. |
| `src` | text | Where it came from, if there are several sources. |
| `device` | text | The device that it happened on, if there are several in this file. |
| `did` | text | Histories: what was done, in a word or two: "drew", "moved". |
| `note` | text | Histories: the same for people: "drew circle-4". |
| `changes` | list of [Change](#change) | Histories: what changed in the file. |
| `meant` | list of [Change](#change) | Histories: the changes as they were meant, if they came out otherwise, because somebody else had changed the same. |
| `path` | list of 3 × number | Histories: the path of the pointer that led to it: x, y, and how many milliseconds before `t` that was, as a number below 0. `t` is when it was done. |
| `undoes` | whole number | Histories: it took back the change with this number. |
| `redoes` | whole number | Histories: it did the change with this number again. |

### Moment

A moment: microseconds since 1970 (UTC), as programs write it, or a text like "2026-12-26T09:12:03.25Z".

One of: whole number, text.

### Change

A change of one thing in a file: an object, a box, a clip, or the file itself. Things are found by their ids, wherever they are by then. In a page (`.stak`), the boxes are the list `page` of the file, and the lines of a box are its list `lines`.

| Key | Value | Meaning |
| --- | --- | --- |
| `id` | text | The thing, by its id. Without it, the file as a whole. |
| `was` | object | The keys that changed, with what they were. null: it wasn't there. `view/name` is the key `name` in `view`. |
| `now` | object | The same keys, with what they are now. null: it isn't there any more. |
| `added` | any | The thing is new: all of it. |
| `removed` | any | The thing is gone: all that it was. |
| `place` | [Spot](#spot) | Where it was added, was before it was removed, or was moved to. |
| `from` | [Spot](#spot) | Where it was moved away from. |
| `list` | text | Of this list, whose entries have no ids, only some have changed. |
| `at` | whole number | Which is the first of them, counted from 0. |
| `after` | any | The entry before it, if some were only added or only removed. It helps to find the place again. |
| `were` | list | What stood there. |
| `are` | list | What stands there now. |

### Spot

A place in a list of things.

| Key | Value | Meaning |
| --- | --- | --- |
| `in` | text | The thing that has the list. Without it, the file. |
| `list` | text | The key of the list: "objects". |
| `after` | text | The thing before it. Without it, it is the first. |
| `before` | text | The thing after it. Without it, it is the last. |
