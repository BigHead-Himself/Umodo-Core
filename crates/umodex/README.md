# umodex

Umodex: Umodo's index of everything. [`seekore`](../seekore) finds the files; umodex adds what people, apps and agents say
about them (ratings, tags, kinds, links, any other info), does the same for things that aren't files, and searches all of it
together: `@song rating:>4 #live p.album.year:<1980`.

| Part | What it does |
|---|---|
| `log`, `items` | What was said stands in logs, one per device and month (`your-stuff/umodex/<device>/2026-12.jsonl`). The items are put together from the logs of all devices, in whatever order these arrive. |
| `bind`, `anchor` | Which files the items are, and finding them again after they were moved, renamed or replaced. |
| `companion` | Infos that stand in files: a `.jinfo` beside what it describes, and the infos in Umodo's own files. |
| `find`, `bundle`, `see` | Searches items, infos looked at as items (`@tag`, `@rating aggregate(1)`), and what is connected (`p.album.year`). |
| `ask`, `results`, `live`, `export` | Order, groups and columns; results that stay up to date; results as `.got`, JSON or CSV. |
| `link` | Follows a link (`.ulink`) to a file, wherever that was moved to. |
| `serve`, `main` | The program `umodex`, for people and for other programs. |

The files are described in [`formats/`](../../formats/README.md): [`entries`](../../formats/entries.md) (the logs),
[`jinfo`](../../formats/jinfo.md), [`link`](../../formats/link.md), [`seek`](../../formats/seek.md),
[`got`](../../formats/got.md), and [how a search is written](../../formats/search.md).

## From a terminal

```sh
umodex --root D:/Music find "ext:flac rating:>4" --sort "rating desc; title"
umodex say D:/Music/a.flac rating=5 @song "#live"
umodex about D:/Music/a.flac
umodex explain "size:>1gb !ext:iso"
umodex serve                                 # one question per line, one answer per line, both JSON (see serve.rs)
```

`umodex --help` lists the rest. Without `--root` it indexes all disks; without `--profile` its logs are in `~/.umodo`.

## In a program

```rust
use std::{path::Path, time::Duration};
use umodex::{Setup, Umodex};

fn songs(profile: &Path) -> Result<usize, String> {
    let setup = Setup { logs: profile.join("your-stuff/umodex"), device: "desk".into(), ..Default::default() };
    let u = Umodex::open(setup, |_news| {})?;
    u.wait(Duration::from_secs(60));
    let mut act = u.about("D:/Music/a.flac")?;     // it becomes an item by being spoken of
    act.set.put("rating", 5);
    u.say(vec![act])?;                             // returns when it is safe on the disk
    let _open = u.live("#work", |_| println!("there may be something else to see"));
    Ok(u.search("@song rating:>4", 0..50).total)   // a page has rows and groups too
}
```

## Tests

`cargo test -p umodex`. They make their own folders and remove them: `items` (logs of several devices in any order),
`files` (files that are moved, replaced and copied while the index runs or doesn't), `companions`, `links`, `results`.
