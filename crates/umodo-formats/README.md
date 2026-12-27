# umodo-formats

Reads, checks and writes every file format of Umodo, and reads the text of its searches. The formats themselves are described
in [`formats/`](../../formats/README.md), one page per type, with a JSON Schema and examples; both are generated from the types
in this crate, so they can't say something else than the code.

| Part | What it is for |
|---|---|
| `types`, `registry` | All types as Rust types: `doo/1`, `menu/1`, `draw/1`, … |
| `doc` | A file while a program works with it. Keys that the program doesn't know stay where they are. |
| `disk` | Saving so that a file is never half written, and taking in what somebody else has written meanwhile. |
| `history`, `tracks` | What happened to a file (`.tcore`), undo, and any other series of moments. |
| `merge` | Two versions of a file that began as the same one. |
| `query`, `pattern`, `formula`, `value`, `time`, `infos`, `arrange` | The search text, formulas, and values with their units. |
| `address`, `ids`, `keys` | Addresses of things, IDs, names of keys. |
| `json`, `schema`, `docs` | JSON as people like to read it, the schemas, and the pages in `formats/`. |

```rust
use std::path::Path;
use umodo_formats::{doc::File, types::draw::Drawing};

fn rename(path: &Path) -> Result<(), String> {
    let mut f = File::<Drawing>::load(path).map_err(|e| e.to_string())?; // says in plain words what is wrong, and where
    f.data.head.title = Some("Plan".into());
    f.save(path)?;                                                       // what it doesn't know, and what others wrote meanwhile, stays
    Ok(())
}
```

```sh
cargo test -p umodo-formats
cargo run -p umodo-formats --example formats -- docs        # writes formats/*.md and formats/schemas/ anew
cargo run -p umodo-formats --example formats -- check <files>
python tools/ai-test/run.py                                 # can a small AI model read, change and write the formats?
```
