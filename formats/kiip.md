# Kiips (`kiip/1`)

Parts of videos, music and podcasts that somebody picked, to be played one after the other. Others find the media through their ids on platforms and catalogs.

- Files: `name.kiip`
- Used by: Curator, Umofy
- Kind: one JSON object
- JSON Schema: [schema](schemas/kiip-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`Best parts.kiip`](examples/Best%20parts.kiip)

```json
{
  "umodo": "kiip/1",
  "title": "Best parts",
  "share": {"by": "BigHead", "license": "CC0-1.0"},
  "media": {
    "sinnerman": {
      "title": "Sinnerman",
      "by": "Nina Simone",
      "length": 622,
      "ids": ["isrc:USPR36503030", "youtube:QH3Fx41Jpl4"],
      "sounds-like": ["chromaprint:AQADtEmSJEkSRUn"]
    },
    "talk": {"title": "How to pack", "length": 900, "web": ["https://example.org/talk"]}
  },
  "play": [
    {
      "of": "sinnerman",
      "from": 272.5,
      "to": 391,
      "title": "The claps",
      "tags": ["rhythm"],
      "infos": {"rating": 5}
    },
    {"of": "talk", "from": 30, "to": 95.5, "speed": 1.5}
  ],
  "skip": [{"of": "talk", "from": 0, "to": 30, "title": "Greetings"}],
  "between": -1.5
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `media` (needed) | names with [Medium](#medium) | The media, each under a name that is used below. |
| `play` (needed) | list of [Kiip](#kiip) | What is played, in this order. |
| `skip` | list of [Kiip](#kiip) | Parts that are left out whenever these media play. |
| `shuffle` | yes or no |  |
| `repeat` | yes or no |  |
| `between` | number | The seconds of silence, or of overlap if less than 0, between two of them. |

### Medium

A medium, and how anybody finds the same one: in their files, or on a platform that they use.

| Key | Value | Meaning |
| --- | --- | --- |
| `title` | text |  |
| `by` | text | Who made it: the band, the channel, the author. |
| `length` | number | How long this version is, in seconds. |
| `ids` | list of text | Its ids on platforms and in catalogs: "youtube:dQw4w9WgXcQ", "spotify:track:4uLU6…", "isrc:USRC17607839", "musicbrainz:recording:…", "imdb:tt0111161". |
| `web` | list of text |  |
| `sounds-like` | list of text | Fingerprints of the sound, like "chromaprint:AQADtN…". |
| `file` | [Link](#link) | The user's own file. Umodo leaves it out when the kiip is passed on. |
| `item` | text |  |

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

### Kiip

A part of a medium.

| Key | Value | Meaning |
| --- | --- | --- |
| `of` (needed) | text | The medium, by its name in `media`. |
| `from` | number | Seconds from the beginning of the medium. Without it, from the beginning. |
| `to` | number | Without it, to the end. |
| `title` | text |  |
| `about` | text |  |
| `tags` | list of text |  |
| `infos` | [Infos](#infos) |  |
| `area` | 4 × number | For videos: which part of the picture: left, top, width, height, as shares from 0 to 1. |
| `speed` | number |  |
| `outline` | list of [Point](#point) | The line that a drawdoo makes around something in the picture. |
| `id` | text |  |

### Point

A point of an object.

One of: 2 × number, [PointMore](#pointmore).

### PointMore

What a point has of its own.

| Key | Value | Meaning |
| --- | --- | --- |
| `at` (needed) | 2 × number |  |
| `width` | number |  |
| `curve` | number |  |
| `round` | 2 × number | How far its rounded corner reaches along the line before it and after it. |
| `even` | yes or no | Both sides of the rounded corner reach as far. |
| `turn` | 2 × number | How far the line's direction before and after the point is turned from what follows by itself, in degrees. |
| `reach` | 2 × number | How far those directions reach: 1 is as in a circle. |
| `pixel` | 2 × number | For a picture that goes with its points: the pixel of the picture that is here. |
| `hidden` | yes or no | Nothing shows where it is, and nobody can take hold of it. The line stays as it is. |
| `id` | text | Its name, if something else speaks of it. |
