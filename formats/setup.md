# Setup (`setup/1`)

The apps, plugins and bridges that a profile uses.

- Files: `setup/setup.json`
- Used by: Umodo
- Kind: one JSON object
- JSON Schema: [schema](schemas/setup-1.schema.json)
- What all files share, and how values, times, colors and addresses are written: [README](README.md)

## Examples

[`setup.json`](examples/setup.json)

```json
{
  "umodo": "setup/1",
  "uses": [
    {"package": "drawdoo", "version": ">=1.2"},
    {"package": "tidy-tabs"},
    {"package": "blender-bridge", "off": true}
  ]
}
```

## Keys

| Key | Value | Meaning |
| --- | --- | --- |
| `uses` (needed) | list of [Uses](#uses) |  |

### Uses

A package that is used.

| Key | Value | Meaning |
| --- | --- | --- |
| `package` (needed) | text | Its name. |
| `version` | text | The version that is needed, like ">=1.2". |
| `web` | text | Where it comes from, if not from Umodo's own catalog. |
| `off` | yes or no |  |
| `denies` | list of text | What it asked for and isn't allowed to do. |
| `keeps` | yes or no | It stays at the version that it has, and isn't updated by itself. |
