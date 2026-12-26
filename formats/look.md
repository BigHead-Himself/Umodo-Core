# Theme (`look/1`)

Colors, shapes and fonts. Only what is different from the theme that it starts from.

- Files: `name.ulook`
- Used by: Themes
- Kind: one JSON object
- JSON Schema: [schema](schemas/look-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`Mint night.ulook`](examples/Mint%20night.ulook)

```json
{
  "umodo": "look/1",
  "title": "Mint night",
  "scheme": "dark",
  "base": "dark-umodo",
  "share": {"by": "BigHead", "license": "CC0-1.0"},
  "colors": {
    "bg": "#0f1020",
    "panel": "#17182c",
    "raised": "#20223c",
    "text": "#e6e8f5",
    "accent": "#6ee7c5",
    "accent-2": "#b39dff",
    "on-accent": "#0b1a16",
    "danger": "#ff5c7a"
  },
  "shape": {"round": 10, "bevel": 0.3, "glow": 0.5},
  "fonts": {"text": "Segoe UI 10.5", "mono": "Cascadia Code, Consolas 10"},
  "parts": {"progress": {"done": "#6ee7c5"}},
  "places": {"explorer/contents": {"active-icon": "#ff0000"}}
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `colors` | names with [Color](#color) | The colors that everything is drawn with, by their names. See `formats/look.md` for all of them. |
| `shape` | [Shape](#shape) | Rounding, borders, shadows and the like, by their names. |
| `fonts` | [Fonts](#fonts) |  |
| `parts` | names with object | Changes for one kind of control or part, by its name: {"progress": {"done": "#00ff00"}}. |
| `places` | names with object | Changes for one place, by its app and its name: {"explorer/contents": {"active-icon": "#ff0000"}}. |
| `background` | [Background](#background) | What is behind it. For menus. |
| `base` | text | The theme that it starts from, by its file or its name. Without it, Umodo's own dark or light one. |
| `scheme` | [Scheme](#scheme) |  |

### Color

A color: #rrggbb, #rrggbbaa for a see-through one, or the name of a color of the theme, like "accent".

### Shape

| Key | Value | Meaning |
| --- | --- | --- |
| `round` | number | How round corners are, in points. |
| `border` | number | How thick borders are, in points. |
| `bevel` | number | How far raised things stand out: 0 is flat, 1 is a lot. |
| `glow` | number | How strongly lit things glow, from 0 to 1. |
| `shadow` | number | How dark shadows are, from 0 to 1. |
| `solid` | number | How see-through surfaces are: 1 is not at all. |
| `room` | number | How much room there is around things: 1 is normal. |
| `tint` | number | How strongly tags and groups are tinted with their colors, from 0 to 1. |

### Fonts

Fonts are written with their name, thickness and size: "Segoe UI Semibold 16". Several names, separated by commas, are tried in this order.

| Key | Value | Meaning |
| --- | --- | --- |
| `text` | text |  |
| `title` | text |  |
| `mono` | text | For code. |
| `small` | text |  |

### Background

What is behind a menu.

| Key | Value | Meaning |
| --- | --- | --- |
| `color` | [Color](#color) |  |
| `picture` | text | A picture file, or "screen" for what was on the screen. |
| `blur` | number | How blurred it is, in points. |
| `dark` | number | How dark it is made, from 0 to 1. |
| `covers` | [Covers](#covers) | It covers this much. |

### Covers

One of: `menu`, `monitor`, `screen`.

### Scheme

One of: `dark`, `light`.
