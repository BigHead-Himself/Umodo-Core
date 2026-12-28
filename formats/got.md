# Results (`got/1`)

What a search found, one line per result. The first line says which search it was, and when.

- Files: `name.got`
- Used by: Explorer
- Kind: one JSON object per line (JSONL); the first line describes the file
- JSON Schema: [first line](schemas/got-1.head.schema.json), [other lines](schemas/got-1.line.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`Best songs.got`](examples/Best%20songs.got)

```json
{"umodo":"got/1","seek":"Best songs.seek","find":"@song rating:>4 #!live","time":"2026-12-26T09:12:03Z","count":2,"show":["rating","length"]}
{"item":"song","id":"0193f2a0-7c1e-7b3a-9d55-2f1e8c0a4b6d","title":"Sinnerman","file":"C:/Music/Nina Simone/Pastel Blues (1965)/10 - Sinnerman.flac","size":61203441,"infos":{"rating":5,"length":{"duration":"10m22s"}}}
{"item":"song","id":"0193f2a0-9b20-7c44-8a10-5d6e7f809a1b","title":"So What","infos":{"rating":4.5,"length":{"duration":"9m22s"}}}
```

## Keys of the first line

| Key | Value | Meaning |
| --- | --- | --- |
| `seek` | text | The saved search that was run. |
| `find` | text | The search itself. |
| `in` | list of text |  |
| `time` | text | When. |
| `count` | whole number | How many were found. The file can hold fewer. |
| `show` | list of text | The infos that each line has, in this order. |
| `sort` | list of text | The order of the lines, as in a saved search: ["rating desc"]. |
| `group` | list of text | What they were grouped by: ["genre", "date by year"]. What has several values has a line in each group. |

## Keys of the other lines

| Key | Value | Meaning |
| --- | --- | --- |
| `file` | text | The path of a file. |
| `folder` | text | The path of a folder. |
| `id` | text | Its ID in Umodex, if it is an item. |
| `item` | text | What kind of item it is. |
| `title` | text |  |
| `part` | text | Which part of the file it is. |
| `size` | whole number |  |
| `modified` | text |  |
| `infos` | [Infos](#infos) |  |
| `tags` | list of text |  |
