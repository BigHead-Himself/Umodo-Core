# Settings (`settings/1`)

The settings of one app or plugin that are different from how they come.

- Files: `setup/settings/<app>/settings.json`
- Used by: Umodo
- Kind: one JSON object
- JSON Schema: [schema](schemas/settings-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`settings.json`](examples/settings.json)

```json
{
  "umodo": "settings/1",
  "of": "idex",
  "set": {"canvas/grid": 24, "canvas/snap": true},
  "when": [{"when": {"system": "linux"}, "set": {"canvas/gpu": "gl"}}]
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `of` (needed) | text | What they are of: "core", "drawdoo", "plugin/tidy-tabs". |
| `set` | object | The settings, by their names: {"canvas/grid": true}. |
| `when` | list of [SetWhen](#setwhen) | Settings that hold only under some conditions: on one device, or on one system. They go before those in `set`, and those of a device before those of a system. |

### SetWhen

| Key | Value | Meaning |
| --- | --- | --- |
| `when` (needed) | [Holds](#holds) |  |
| `set` (needed) | object |  |

### Holds

Conditions; all that are named must hold.

| Key | Value | Meaning |
| --- | --- | --- |
| `app` | [OneOrMany](#oneormany) | The program in front: "blender.exe", or several of which one is. |
| `window` | text | Text in the title of the window in front. * and ? work as in a search. |
| `area` | text | The area of Umodo under the mouse: "Explorer/Contents". |
| `text-field` | yes or no | Whether the cursor is in a field for text. |
| `track` | text | The latest value on a track of trakore, compared as in a search: {"track": "app.idle", "is": ">5m"}. |
| `variable` | text | A variable that doos and hotkeys can set. |
| `is` | any | What the track or the variable must be: "draw", ">5", "3..5". Without it, anything but nothing, false or 0. |
| `hours` | 2 × text | Between two times of the day: ["22:00", "06:00"]. |
| `days` | list of [Day](#day) | On these days. |
| `system` | [OneOrMany](#oneormany) | "windows", "linux", "macos", "android" or "ios", or several of them. |
| `device` | [OneOrMany](#oneormany) | The name of the device, as `umodo.json` says it, or several of which it is one. |
| `if` | text | A formula over the infos of what is selected, like "rating > 3". |
| `not` | [Context](#context) | What must not hold. |

### OneOrMany

One text, or a list of them.

One of: text, list of text.

### Day

One of: `mon`, `tue`, `wed`, `thu`, `fri`, `sat`, `sun`.

### Context

A condition: the name of a context that a program brings ("boxcore:caret-in-stak"), or an object that says what must hold.

One of: text, [Holds](#holds).
