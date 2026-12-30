# Entries outside (`entries/1`)

Everything that Umodo wrote outside of its main folder, so that it can be taken away again.

- Files: `local/os-entries.jsonl`
- Used by: Umodo
- Kind: one JSON object per line (JSONL); the first line describes the file
- JSON Schema: [first line](schemas/entries-1.head.schema.json), [other lines](schemas/entries-1.line.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`os-entries.jsonl`](examples/os-entries.jsonl)

```json
{"umodo":"entries/1"}
{"entry":"registry","at":"HKCU/Software/Classes/.stak","time":"2026-12-26T09:12:03Z","about":"Opens staks with Umodo"}
{"entry":"shortcut","at":"~/.config/autostart/umodo.desktop","holds":"[Desktop Entry]\nExec=…","time":"2026-12-26T09:12:03Z","about":"Starts Umodo at login","gone":true}
```

## Keys of the first line

## Keys of the other lines

| Key | Value | Meaning |
| --- | --- | --- |
| `entry` (needed) | text | What it is: "registry", "file", "shortcut", "service", "file-type". |
| `at` (needed) | text | Where it is. |
| `time` | [Moment](#moment) |  |
| `about` | text | What it is for. |
| `holds` | any | What Umodo wrote there. |
| `was` | any | What was there before. |
| `package` | text | The package that it belongs to. |
| `gone` | yes or no | It has been taken away. |
| `systems` | [OneOrMany](#oneormany) |  |

### Moment

A moment: microseconds since 1970 (UTC), as programs write it, or a text like "2026-12-26T09:12:03.25Z".

One of: whole number, text.

### OneOrMany

One text, or a list of them.

One of: text, list of text.
