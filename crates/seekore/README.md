# seekore

Finds files by their names while one types, on every system that Umodo runs on: Windows, Linux, Android (32 and 64 bits),
macOS and iOS. It is Umodo's own "Everything": it reads each disk once, keeps the list in memory, and hears of every
change from then on. It knows nothing but files. What people say about them (tags, ratings, links) is added by
[`umodex`](../umodex), which is built on top of it.

| Part | What it does |
|---|---|
| `disk`, `names`, `build` | The index of a disk: 45 to 75 bytes per file, all names in one long text without capitals and accents. |
| `scan`, `ntfs`, `sys` | Reads a disk: on Windows the table of all files at once, if it may be opened; otherwise folder by folder. |
| `watch`, `live` | Hears of changes, looks at what was reported, and puts what is there into the index. |
| `plan`, `find`, `found` | Turns a search into tests, runs them over the names, and puts the results in order. |
| `store` | The index as a file, so that there is something to search right after a start. |
| `seeker` | All disks as one, disks that come and go, and searches that stay up to date. |

How searches are written is described in [`formats/search.md`](../../formats/search.md); the crate `umodo-formats` reads
them.

## Using it

```rust
use seekore::{find::OnlyFiles, found::Sort, plan::Plan, seeker::{Seeker, Setup}};
use std::{sync::Arc, time::Duration};
use umodo_formats::time::Now;

fn reports() -> Result<Vec<String>, String> {
    let files = Seeker::start(Setup::default(), |_, _| {})?; // all disks, each on a thread of its own
    files.wait(Duration::from_secs(60));
    let found = files.search(&Plan::read("report ext:pdf dm:thisyear", &Now::here()), Sort::default(), &OnlyFiles, None);
    let first = files.with(|disks| found.rows(disks, 0..20).unwrap_or_default().iter().map(|h| disks[h.disk].path(h.entry)).collect());
    // The same search, but it stays open and says when there is something else to see.
    let _open = files.live(|now| Plan::read("report ext:pdf dm:thisyear", now), Sort::default(), Arc::new(OnlyFiles), |_| println!("again"));
    Ok(first)
}
```

The example program `seek` shows it from a terminal:

```sh
cargo run --release -p seekore --example seek -- disks
cargo run --release -p seekore --example seek -- scan D:/ d.idx          # reads a disk, keeps the index
cargo run --release -p seekore --example seek -- find d.idx "ext:jpg size:>5mb"
cargo run --release -p seekore --example seek -- watch C:/Work 30        # says what changes, for 30 seconds
```

## What to know

- **No report is believed.** What a system says about changes comes late, twice or in another order. A report only means
  "look there again". Where a disk numbers its files (NTFS, everything on Linux, Android and macOS), a folder is called by its
  number, so that what is in one never ends up in another that has its place by now. On other disks (exFAT, FAT32,
  network), a folder is read once more when it was moved a moment after somebody looked into it.
- **It needs no administrator rights.** On Windows a normal user can't open the file table of `C:`. It is then read folder by
  folder, which takes seconds more, and folders that are closed to the user are missing.
- **A number isn't a name for ever.** NTFS, ext4 and f2fs give the number of a deleted file to the next new one, often at once.
  NTFS counts how many times a number was given, Linux has a generation for it; both are part of `Number`, so that the
  two files are told apart. Android says neither. Where the system reports a move with both names, `Changed.moved` has the
  pair: that helps there too.
- **A mistake in a program** that is told of the news (`tell` panics) doesn't end the index: it says `State::Away`, reads all
  of it again after 2 seconds, and waits longer each time that it happens again.
- **Before a disk is taken out**, call `Seeker::let_go(path, …)`: nothing on it stays open, and it is watched again once it
  was away. On Linux a disk that is only watched can be unmounted without that.
- **Android** shows all files of the shared storage only to apps with the permission "All files access". The app's own
  folders need no permission.

## Tests

```sh
cargo test -p seekore                                        # in the folder for temporary files
LIVE_DIR=G:/ MORE=5 cargo test -p seekore --test live        # on another disk, five times as much
SEED=7 cargo test -p seekore --test live                     # other files, other steps
sudo sh tests/linux-disks.sh <the live test program> <user>  # Linux: ext4, btrfs, xfs, f2fs, exFAT, FAT32; as user and as root
sudo sh tests/linux-unmount.sh <the example seek> <user>     # Linux: unmounting a disk that is indexed
python tools/with_everything.py <seek> <es.exe> D:           # Windows: the same files as the program Everything?
python ../../tools/android-tests/run.py seekore:live         # Android: as an app, with an app's rights
```

`live` creates, changes, moves and removes files at random, as quickly as the disk lets it, and then compares the whole
index with the disk. Errors in it show up once in a hundred runs, mostly while the computer has much else to do: after a
change in `src/watch`, run it with many seeds, several at the same time. `search` compares each search with a slow and simple one. `seeker` keeps many searches open meanwhile.

macOS and iOS are written and compile, but have never run.
