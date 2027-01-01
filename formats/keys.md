# Hotkeys (`keys/1`)

A set of hotkeys and hotstrings: the keys, what they run, and when they hold.

- Files: `name.ukeys`
- Used by: Hotkeys
- Kind: one JSON object
- JSON Schema: [schema](schemas/keys-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`Explorer.ukeys`](examples/Explorer.ukeys)

```json
{
  "umodo": "keys/1",
  "title": "Explorer",
  "about": "The hotkeys that Explorer brings. Changes are kept in the user's own set.",
  "keys": [
    {
      "hotkey": "F2",
      "id": "rename",
      "does": "rename.py",
      "when": [{"area": "Explorer/Contents"}],
      "title": "Rename"
    },
    {
      "hotkey": "CapsLock+F",
      "id": "find",
      "does": {"seek": "path:{folder}"},
      "about": "Searches the folder of the window in front."
    },
    {
      "hotkey": "RMouse",
      "id": "menu",
      "type": "quick",
      "within": "250ms",
      "still": 6,
      "does": {"menu": "Files.umenu"},
      "when": ["explorer:over-item", {"not": {"app": ["blender.exe", "photoshop.exe"]}}]
    },
    {
      "hotkey": "Space",
      "type": "twice",
      "within": "200ms",
      "does": "explorer:preview",
      "does-twice": "explorer:preview-large"
    },
    {"hotkey": "Ctrl+Down", "type": "loop", "every": "40ms", "does": "explorer:next", "passes": true},
    {"hotstring": "##date", "then": "nothing", "does": {"types": "=format(now, \"yyyy-MM-dd\")"}}
  ],
  "changes": [{"of": "idex/new-box", "hotkey": "Ctrl+Enter"}, {"of": "idex/split-box", "off": true}]
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `keys` (needed) | list of [Hotkey](#hotkey) | The hotkeys. |
| `changes` | list of [Change](#change) | Changes to the hotkeys of other sets, by their ids. |
| `when` | list of [Context](#context) | Contexts that hold for all hotkeys here. |
| `off` | yes or no | Turned off. |

### Hotkey

A hotkey: keys, and what they run in which contexts. `hotkey` is pressed, `hotstring` is typed.

| Key | Value | Meaning |
| --- | --- | --- |
| `hotkey` | text | The keys, the held ones first: "Ctrl+Shift+G", "CapsLock+D", "LAlt+LMouse". Any key can be held. [KeyG] is the key in that place, whatever is printed on it. |
| `hotstring` | text | Letters that are typed: "##", "btw". |
| `id` | text | Its name, so that a user's own set can change it. |
| `type` | [HotkeyType](#hotkeytype) | "press" if left out. |
| `does` | [Does](#does) | What it runs. |
| `does-twice` | [Does](#does) | What it runs when pressed twice, for the type "twice". |
| `does-after` | [Does](#does) | What it runs when it is let go, for the type "drag". |
| `when` | list of [Context](#context) | Contexts that must all hold. For one or the other, there are two hotkeys. |
| `within` | [Duration](#duration) | How long it waits for the second press ("twice"), or how quick the press must be ("quick"). |
| `still` | number | For "quick": how far the mouse may move meanwhile, in points. |
| `every` | [Duration](#duration) | For "loop": the time between two runs. |
| `times` | whole number | For "loop": the most runs. Without it, until the key is released. |
| `then` | text | For a hotstring: what must be typed after it, or "nothing" to run at once. Without it, a space or punctuation. |
| `passes` | yes or no | The keys also do what they usually do. |
| `stays` | yes or no | For a hotkey of a menu: the menu stays open, and shows what has changed. |
| `off` | yes or no | Turned off. |
| `title` | text | Its name for people. Without it, the keys and the type: "Ctrl+G (Press)". |
| `about` | text | What it is for. |
| `infos` | [Infos](#infos) |  |

### HotkeyType

- `press`: Runs once when the last key goes down.
- `drag`: It lasts as long as the key is held: the last key or button that it presses stays down until then.
- `twice`: One thing when pressed once, another when pressed twice.
- `loop`: Again and again while the key is held.
- `release`: When the key goes up, whatever else it did.
- `quick`: Only if the key goes up again soon, and the mouse has hardly moved.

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

### OneOrMany

One text, or a list of them.

One of: text, list of text.

### Day

One of: `mon`, `tue`, `wed`, `thu`, `fri`, `sat`, `sun`.

### Duration

How long: "250ms", "1.5s", "1h30m", "4d".

### Change

What the user changed about a hotkey that a program brings. Only what is different is here.

| Key | Value | Meaning |
| --- | --- | --- |
| `of` (needed) | text | The set and the hotkey: "boxcore/new-box". |
| `hotkey` | text | The keys, the held ones first: "Ctrl+Shift+G", "CapsLock+D", "LAlt+LMouse". Any key can be held. [KeyG] is the key in that place, whatever is printed on it. |
| `hotstring` | text | Letters that are typed: "##", "btw". |
| `id` | text | Its name, so that a user's own set can change it. |
| `type` | [HotkeyType](#hotkeytype) | "press" if left out. |
| `does` | [Does](#does) | What it runs. |
| `does-twice` | [Does](#does) | What it runs when pressed twice, for the type "twice". |
| `does-after` | [Does](#does) | What it runs when it is let go, for the type "drag". |
| `when` | list of [Context](#context) | Contexts that must all hold. For one or the other, there are two hotkeys. |
| `within` | [Duration](#duration) | How long it waits for the second press ("twice"), or how quick the press must be ("quick"). |
| `still` | number | For "quick": how far the mouse may move meanwhile, in points. |
| `every` | [Duration](#duration) | For "loop": the time between two runs. |
| `times` | whole number | For "loop": the most runs. Without it, until the key is released. |
| `then` | text | For a hotstring: what must be typed after it, or "nothing" to run at once. Without it, a space or punctuation. |
| `passes` | yes or no | The keys also do what they usually do. |
| `stays` | yes or no | For a hotkey of a menu: the menu stays open, and shows what has changed. |
| `off` | yes or no | Turned off. |
| `title` | text | Its name for people. Without it, the keys and the type: "Ctrl+G (Press)". |
| `about` | text | What it is for. |
| `infos` | [Infos](#infos) |  |
