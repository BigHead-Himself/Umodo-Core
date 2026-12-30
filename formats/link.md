# Link (`link/1`)

A link to a file, a folder or a page that still works after it was moved or renamed, on every system.

- Files: `name.ext.ulink`
- Used by: Umodex
- Kind: one JSON object
- JSON Schema: [schema](schemas/link-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`scene.blend.ulink`](examples/scene.blend.ulink)

```json
{
  "umodo": "link/1",
  "file": "../../Blender/scene.blend",
  "seen": "2026-12-26T09:12:03Z",
  "paths": {"pc-main": "C:/Work/Blender/scene.blend", "laptop": "/home/me/Blender/scene.blend"},
  "ids": ["ntfs:60ce708e9c336bbd:5000000012ab4"],
  "size": 48213004,
  "changed": "2026-12-20T18:03:11Z",
  "quick": "qf1:3f9a0c55d17e2b84780ac6cf3204d46b",
  "hash": "blake3:e1f0a9b8c7d6e5f40312233445566778899aabbccddeeff00112233445566778",
  "names": ["untitled.blend"]
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `file` | text | The path of the file, from the folder of the file that says it. |
| `folder` | text | The path of the folder, if it is a folder. |
| `item` | text | Its item in Umodex. |
| `part` | text | Which part of it is meant: "page=3", "title=Costs" (a title in the text), "t=10,20" (seconds), "xywh=percent:10,10,50,50", "sheet=Costs", "box=c7k2". |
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
| `peek` | yes or no | Only to look at: what is opened through this link can't be changed. |
