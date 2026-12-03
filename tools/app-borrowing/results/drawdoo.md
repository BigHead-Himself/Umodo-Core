# Drawdoos without Drawdoo (angle 5, the data side)

Run 2026-12-03T15:42:50. Files: O:\Mindoos\Drawdoos (the user's real drawdoos; only counts and timings here).

## With the drawdoo-core of this branch (the installed Drawdoo)

```
files: 20 (1 with rounded corners, a field newer than the first files)
read by this drawdoo-core: 20; failed: 0
objects: 186 (99 closed), samples after flattening: 6291
time: reading 1.2 ms, geometry 1.1 ms, masks 10.3 ms (2398258 mask pixels)
```

## With the older drawdoo-core (branch drawdoo, 6eafc03)

```
older drawdoo-core (branch drawdoo): read 20 of 20 files (186 objects); failed 0
  files with the newer rounded-corner field: 1, of which read: 1 (the field is silently dropped: rounded corners come out sharp)
```

## Same files, same format number (1), two versions: object bounds compared

```
installed Drawdoo built 2026-12-02T05:08
written before: 180 objects; bounds differ by more than 2 px: 101, 10 px: 78, 50 px: 24; largest 312 px
written after: 6 objects; bounds differ by more than 2 px: 0, 10 px: 0, 50 px: 0; largest 0 px
```
