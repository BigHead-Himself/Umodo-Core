# bench-data-index

Research benchmark from 2026-11-17, written up in
`C:\WORKSPACE\N-ALL\UMOD\Research\Data index and live queries - Dataview, Datacore, Bases.md`.
Not part of the Umodo workspace (it has its own `[workspace]` table); committed 2026-12-03.

- `src/main.rs`: a Umodo-style metadata index in Rust (parse, store, bitmap indexes, live queries,
  cache, SQLite comparison, 100k / 1M scale). Run: `cargo run --release -- <vault folder> <scratch folder>`.
- `obsidian/`: the vault generator and the scripts that timed Dataview 0.5.68, Datacore 0.1.29 and Bases
  in a separate Obsidian instance (`--user-data-dir` + `--remote-debugging-port=9333`) through DevTools.
  Paths inside point at the job folder used on 2026-11-17 and need adjusting.
- `results/`: raw output of the 2026-11-17 runs.
