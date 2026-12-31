# Trigger (`when/1`)

Something that runs by itself when something else happens.

- Files: `name.uwhen`
- Used by: Triggers
- Kind: one JSON object
- JSON Schema: [schema](schemas/when-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`Sort downloads.uwhen`](examples/Sort%20downloads.uwhen)

```json
{
  "umodo": "when/1",
  "title": "Sort downloads",
  "on": {"finds": "@file in:downloads ext:pdf"},
  "does": [{"doo": "sort-pdf.py", "with": {"file": "{file}"}}, "umodo:notify"],
  "when": [{"hours": ["08:00", "23:00"]}, {"not": {"variable": "presenting"}}],
  "rest": "10s"
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `on` (needed) | [Listener](#listener) | What it waits for. |
| `does` (needed) | [Does](#does) | What runs then. |
| `when` | list of [Context](#context) | Only if all of these hold. |
| `cases` | list of [Case](#case) | Different things in different cases. The first one whose contexts all hold runs; `does` runs if none of them does. |
| `rest` | [Duration](#duration) | It runs at most once in this time. |
| `asks-first` | yes or no | The user is asked first, and it only runs if they say so. |
| `off` | yes or no | Turned off. |

### Listener

What a trigger waits for. One of the first six keys says what.

| Key | Value | Meaning |
| --- | --- | --- |
| `at` | text | A time of the day: "18:00". |
| `every` | [Duration](#duration) | Again and again after this time: "1h". |
| `track` | text | A track of trakore whose latest value begins to be what `is` says. |
| `finds` | text | Items that a search begins to find: "@file path:Downloads ext:pdf". |
| `event` | text | Something that a program announces: "drawdoo:saved". |
| `program` | [Does](#does) | A program that listens by itself, and says a line whenever it happens. |
| `is` | any | For `track`: what the value must be: ">10m", "blender.exe". |
| `for` | [Duration](#duration) | For `track`: it must have been so for this long. |
| `days` | list of [Day](#day) | For `at` and `every`: on these days. |
| `system` | [OneOrMany](#oneormany) | On these systems. |

### Duration

How long: "250ms", "1.5s", "1h30m", "4d".

### Does

What runs: the name or path of a doo ("rename.py", "umodo:copy"), or an object whose first key says what kind of thing it is.

One of: text, [Call](#call), list of [Does](#does).

### Call

A call. One of the first eight keys says what is called.

| Key | Value | Meaning |
| --- | --- | --- |
| `doo` | text | A doo: a code file, a program, or one that a program brings ("boxcore:new-box"). |
| `doos` | text | A group of doos, by its .udoos file. |
| `menu` | text | Shows a menu, by its .umenu file. |
| `send` | text | Presses keys: "Ctrl+C", or several after each other: "Ctrl+A Ctrl+C". |
| `types` | text | Types a text. |
| `open` | text | Opens a file, a folder, a program or a page. |
| `seek` | text | Shows what a search finds: a .seek file, or the text of a search. |
| `workspace` | text | Restores a workspace, by its .uwork file. One of an app or of an area with its folder: "app-explorer/Reading.uwork". |
| `with` | object | Values for its inputs. "{selection}" stands for what is selected, "=…" for a formula. |

### Day

One of: `mon`, `tue`, `wed`, `thu`, `fri`, `sat`, `sun`.

### OneOrMany

One text, or a list of them.

One of: text, list of text.

### Context

A condition: the name of a context that a program brings ("boxcore:caret-in-stak"), or an object that says what must hold.

One of: text, [Holds](#holds).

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

### Case

What a trigger does in a certain case.

| Key | Value | Meaning |
| --- | --- | --- |
| `does` (needed) | [Does](#does) | What runs then. An empty list does nothing. |
| `when` | list of [Context](#context) | All of these have to hold. |
| `title` | text | "If it is a weekday". Without it, the case is called after its contexts. |
