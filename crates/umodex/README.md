# umodex

Umodex: Umodo's index of everything. [`seekore`](../seekore) finds the files; umodex adds what people, apps and agents say
about them (ratings, tags, kinds, links, any other info), does the same for things that aren't files, and searches all of it
together: `@song rating:>4 #live p.album.year:<1980`.

| Part | What it does |
|---|---|
| `log`, `items` | What was said stands in logs, one per device and month (`your-stuff/umodex/<device>/2026-12.jsonl`). The items are put together from the logs of all devices, in whatever order these arrive. |
| `bind`, `anchor` | Which files the items are, and finding them again after they were moved, renamed or replaced. |
| `companion` | Infos that stand in files: a `.jinfo` beside what it describes, and the infos in Umodo's own files. |
| `inside`, `reading`, `facts` | What stands in files of other programs: artist and length of a song, size of a picture or a film, titles, tags and properties of a note. Only in the files that one asks for, and only where nobody has said anything else. |
| `find`, `bundle`, `see` | Searches items, infos looked at as items (`@tag`, `@rating aggregate(1)`), and what is connected (`p.album.year`). |
| `brought` | Things that apps know: what an app works out from its own files, records and rules is brought by it for as long as somebody looks for it, `@meal` or `@activity when:today`. |
| `ask`, `results`, `live`, `export` | Order, groups and columns; results that stay up to date; results as `.got`, JSON or CSV. |
| `link` | Follows a link (`.ulink`) to a file, wherever that was moved to. |
| `serve`, `main` | The program `umodex`, for people and for other programs. |

The files are described in [`formats/`](../../formats/README.md): [`store`](../../formats/store.md) (the logs),
[`jinfo`](../../formats/jinfo.md), [`link`](../../formats/link.md), [`seek`](../../formats/seek.md),
[`got`](../../formats/got.md), and [how a search is written](../../formats/search.md).

## From a terminal

```sh
umodex --root D:/Music find "ext:flac rating:>4" --sort "rating desc; title"
umodex say D:/Music/a.flac rating=5 @song "#live"
umodex about D:/Music/a.flac
umodex explain "size:>1gb !ext:iso"
umodex --inside "@audio in:D:/Music" --inside "@note" find "artist:nina length:>5m"   # looks into these files too
umodex serve                                 # one question per line, one answer per line, both JSON (see serve.rs)
```

`umodex --help` lists the rest. Without `--root` it indexes all disks; without `--profile` its logs are in `~/.umodo`.

## In a program

```rust
use std::{path::Path, time::Duration};
use umodex::{Setup, Umodex};

fn songs(profile: &Path) -> Result<usize, String> {
    // `inside`: the files that it looks into, for what stands in them.
    let inside = vec!["@audio in:D:/Music".to_string()];
    let setup = Setup { logs: profile.join("your-stuff/umodex"), device: "desk".into(), inside, ..Default::default() };
    let u = Umodex::open(setup, |_news| {})?;
    u.wait(Duration::from_secs(60));
    let mut act = u.about("D:/Music/a.flac")?;     // it becomes an item by being spoken of
    act.set.put("rating", 5);
    u.say(vec![act])?;                             // returns when it is safe on the disk
    let _open = u.live("#work", |_| println!("there may be something else to see"));
    Ok(u.search("@song rating:>4", 0..50).total)   // a page has rows and groups too
}
```

## Things of apps

An app says once which types of things it has. Then anybody finds them, with the same searches as everything else, and the app is only
asked for what somebody looks for.

```rust
u.types("mofoods", vec![Type { app: "mofoods".into(), name: "meal".into(), when: "date".into(), timed: true, usual: "today".into(), ..Default::default() }]);
let open = u.live("@meal when:this-week #good", |_| println!("there may be something else to see"));
for w in u.wanted() {                          // News::Wanted says that this has changed
    u.bring(&w, true, vec![], meals(&w));      // or u.cannot_bring(&w, "why")
}
open.lacks();                                  // whom it waits for, what went wrong, which kinds nobody knows
```

- Most types are brought as a whole: fifty recipes, two thousand recorded tasks. They are laid over the items, as companions are. A thing that is
  a file, a folder or an item stays what it is, with all that was said about it, and nothing of what the app says is written down.
- Of others there is no end, or there are millions (`timed`). They come for the days that the search names, with `when:` or with
  the type's own info, and it has an index of its own for that, which lives as long as the search. If it names none, they come for a
  usual time, or each of them once: an event that comes each week is one event then. Everything in the search has to
  come from apps or from items then; files aren't in it, unless they are items.
- Later, the app brings only what has changed, by the keys that it has chosen for its things. What nobody has looked for in the last minute is
  let go, and comes anew the next time.
- If somebody says something about a thing that only an app knows (a tag for a meal), this is written down with the name of the thing, and is there
  again whenever the app brings it.

## Tests

`cargo test -p umodex`. They make their own folders and remove them: `items` (logs of several devices in any order),
`files` (files that are moved, replaced and copied while the index runs or doesn't), `companions`, `brought`, `links`, `results`, and
`inside`. One of these, `whatever_happens`, does random things with files and compares everything with a simple list of what
should be there. What it finds, it finds only when the computer is busy:

```sh
python tools/many-seeds.py umodex inside whatever_happens --seeds 320 --at-once 32
```

A file is known again by its number on the disk, also when several files have changed places while Umodex wasn't running, or
when its index was lost. If a program has saved in the meantime, the number of the item's file is gone, and what is at its
place is taken for it. In the shared storage of Android, files can be without a number: there, one that was moved a moment ago is
known by its size, its content and the exact time when it was changed.

Files that are saved and moved within the same twentieth of a second are taken for new ones, if the program saves through
another file. So are those to which both happened while Umodex wasn't running.

If a file was moved while Umodex wasn't running, and one that nobody knows is at its old place now, that looks like a program that
has saved and kept the old file under another name. So what was said stays with the place. That is wrong if somebody has renamed
`site` to `site-old` and `site-new` to `site`: then the infos of `site/index.html` are at the new one. While Umodex runs, it sees both
moves, and the infos go along.

`python crates/umodex/tools/speed.py <umodex> <an empty folder> C:` measures it with a whole disk, and ends the program hard while it writes.
On 2026-12-27, three times, with 1.4 million files (SSD, 6 cores) and something said about 95,000 of them:

| | |
|---|---|
| Searches by names, sizes, times, kinds and infos | 3 to 55 ms |
| All files in groups by their extension | 0.4 s |
| Something is said about 1,000 files for the first time, or again | 0.16 s, 0.07 to 0.11 s |
| An open search shows what was said after | 0.05 to 0.07 s |
| Start with what was kept | 3.3 to 3.8 s |
| Memory | 90 MB for the files, and 2.3 KB for each item with five infos |
| Of 19,950 acts that were confirmed before the hard end | all are there |
