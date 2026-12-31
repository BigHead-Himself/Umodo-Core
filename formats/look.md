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

## Names of colors

Those that a file doesn't set follow from the ones that it does: a file with only `bg`, `text`, `accent` and `accent-2` is a whole theme.

| Name | What is drawn with it |
| --- | --- |
| `bg` | the lowest surface |
| `main` | the main parts of areas, between the panels |
| `panel` | panels |
| `raised` | what lies on a panel |
| `raised-2` | what lies on that |
| `inset` | what is set into a panel, like fields |
| `inset-2` | what is set into that |
| `hover` | what the mouse is over |
| `row-hover` | the row of a list that the mouse is over |
| `border` | borders |
| `border-strong` | borders that must be seen |
| `text` | text |
| `text-2` | less important text |
| `text-strong` | titles |
| `muted` | text that is out of use |
| `faint` | hints in empty fields |
| `accent` | the main color: what is chosen or on |
| `accent-2` | the second one |
| `accent-light` | the main color as text |
| `accent-2-light` | the second one as text |
| `accent-ink` | text on the main color, where it is light |
| `on-accent` | text on the main color |
| `minor` | a third color, for what is less important |
| `minor-strong` | the same, stronger |
| `minor-dim` | the same, weaker |
| `danger` | what deletes |
| `danger-text` | the same as text |
| `ok` | what went well |
| `star` | ratings |
| `star-off` | ratings that are empty |
| `support` | calls for support |
| `support-text` | text on those |
| `support-light` | the same, lighter |
| `progress` | progress bars |
| `done` | progress bars that are full |
| `folder` | folders |
| `scroll-thumb` | the handle of a scrollbar |
| `scroll-thumb-hover` | the same under the mouse |
| `switch-track` | the groove of a switch |
| `switch-knob` | its knob |
| `ink` | text on tags |
| `chip-ink` | text on small colored labels |
| `shade` | shadows |
| `backdrop` | what is dimmed behind a window |
| `glow-color` | the glow |
| `tooltip` | tooltips |
| `tooltip-border` | their outer border |
| `app` | app areas and panes: their bullets and what is active in them |
| `app-line` | their borders next to the mouse |
| `app-bar` | the tab bars of app areas |
| `app-panel` | the panels of app areas |
| `inner` | inner areas and slots: their bullets and what is active in them |
| `inner-line` | their borders next to the mouse |
| `inner-bar` | the tab bars of inner areas |
| `inner-panel` | the panels of inner areas |
| `box` | boxes: their bullets |
| `box-line` | their borders next to the mouse |
