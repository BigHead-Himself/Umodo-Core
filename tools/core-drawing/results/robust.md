# What an app can do to the core through draw-core

## 1. 4000 random shapes (seed 20261204)

- Refused by validation: 3638 (colour is negative: 403, is negative: 882, is not a finite number: 881, point or handle is not a finite number: 681, size is negative: 399, size is not a finite number: 392).
- Tessellated (both fill models): 724; panics caught: 0; meshes with numbers that are not finite: 0.
- Slowest: 57.9 ms (2 anchors, 45201 samples, 407069 triangles, Unified). Largest: 407069 triangles (2 anchors, 45201 samples, 407069 triangles, Separate, 51.4 ms).

## 2. The worst shapes the limits let through

| Shape | Time | Samples | Triangles | Mesh bytes |
|---|---|---|---|---|
| 20,000 anchors, every look at 4,096 (valid: true) | 52 ms | 20000 | 351729 | 9662548 |
| 4 anchors with handles 1,000,000 long (valid: true) | 4 ms | 10556 | 63336 | 1604512 |
| 3,000 anchors, a colour each, 8,000 px across (valid: true) | 50 ms | 6000 | 53998 | 1555576 |

## 3. An older app and a newer core

A shape message gains two optional fields in version 2 (an anchor's `glow`, the shape's `opacity`).

| | JSON (96 / 133 bytes) | Compact binary, postcard (45 / 56 bytes) |
|---|---|---|
| Newer core reads an older app's message | read; the new fields take their defaults (None, None) | FAILS: Found an Option discriminant that wasn't 0 or 1 |
| Older app reads a newer core's message | read; the new fields are skipped (anchors 2) | read, but wrong: Shape { id: 7, closed: true, anchors: [Anchor { id: 1, p: [1.0, 2.0], w: 3.0 }, Anchor { id: 1, p: [4.783297641e-314, 1.359403553587e-312], w: 6.4623485e-27 }] } |

draw-core's own `Shape` in JSON: with only a curve and its two colours: read; with an empty look: read.
