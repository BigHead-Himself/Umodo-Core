# Main folder (`main/1`)

What this computer runs: its name, the versions, and where the profiles are.

- Files: `umodo.json`
- Used by: Umodo
- Kind: one JSON object
- JSON Schema: [schema](schemas/main-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`umodo.json`](examples/umodo.json)

```json
{
  "umodo": "main/1",
  "device": "pc-main",
  "machine": "windows:6f1c0b52",
  "core": "1.5.0",
  "packages": {"drawdoo": "1.2.0", "mindoo": "3.4.1"},
  "keep": 3,
  "profiles": [
    {"profile": "mine", "folder": "your-stuff"},
    {
      "profile": "work",
      "folder": {
        "folder": "../OneDrive/Umodo work",
        "paths": {"pc-main": "C:/Users/me/OneDrive/Umodo work"}
      }
    }
  ],
  "profile": "mine"
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `device` (needed) | text | The name of this device, which names its folders in the logs of Umodex and trakore. |
| `core` (needed) | text | The version of the core that runs. |
| `machine` | text | The computer that this folder was set up on. On another one, Umodo asks for a new name. |
| `packages` | names with text | The version of each package that runs. |
| `keep` | whole number | How many older versions are kept. |
| `profiles` | list of [Profile](#profile) | Where the user's folders are. |
| `profile` | text | The profile that opens. |

### Profile

| Key | Value | Meaning |
| --- | --- | --- |
| `profile` (needed) | text |  |
| `folder` (needed) | [Link](#link) |  |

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
