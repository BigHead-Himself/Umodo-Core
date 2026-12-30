# Space (`space/1`)

Says that the folder above is a space, and which one.

- Files: `_space/id.json`
- Used by: Umodo
- Kind: one JSON object
- JSON Schema: [schema](schemas/space-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`id.json`](examples/id.json)

```json
{
  "umodo": "space/1",
  "title": "Trip to Portugal",
  "id": "0193f2a0-7c1e-7b3a-9d55-2f1e8c0a4b6d",
  "made": "2026-12-26T09:12:03Z",
  "draw": "Timeline.draw"
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `id` (needed) | text | Its id, which it keeps when it is renamed, moved or copied to another computer. |
| `made` | text |  |
| `was` | list of text | The ids of spaces that became part of it. Links that were made there still work. |
| `copy-of` | text | It was copied from this space. |
| `draw` | text | The drawdoo that opens with it: its path from the folder of the space. |
