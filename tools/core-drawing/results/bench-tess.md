# Tessellation speed (release build, one thread, x86_64)

| Shape and looks | Median us | p95 us | Samples | Corners (vertices) | Triangles | Bytes (meshes + fields) | Shape as JSON (bytes) |
|---|---|---|---|---|---|---|---|
| button 200x40: fill | 20.3 | 29.1 | 20 | 124 | 122 | 3944 | 693 |
| button: fill, no anti-aliasing | 15.9 | 28.0 | 20 | 124 | 122 | 3944 | 693 |
| button: fill + 1 px curve | 32.2 | 55.9 | 20 | 332 | 434 | 11848 | 693 |
| button: fill + raise bevel | 42.1 | 60.6 | 20 | 384 | 538 | 14136 | 729 |
| button: fill + sink bevel | 35.9 | 58.8 | 20 | 384 | 538 | 14136 | 731 |
| button: fill + glow 12 | 33.6 | 54.3 | 20 | 436 | 642 | 16424 | 740 |
| button: fill gradient (colours at the corners) | 21.6 | 22.7 | 26 | 142 | 140 | 4520 | 997 |
| button: fill gradient (computed texture) | 1171.3 | 1292.9 | 26 | 142 | 140 | 13996 (2369 texels) | 997 |
| button: everything | 76.7 | 112.7 | 26 | 1012 | 1532 | 38624 | 1080 |
| button: 6 px tube curve | 41.4 | 56.3 | 20 | 592 | 954 | 23288 | 704 |
| free-hand line, 30 anchors, 1200 px | 66.8 | 116.9 | 133 | 966 | 1422 | 36384 | 4748 |
| free-hand line, 120 anchors, 1600 px | 60.1 | 102.4 | 141 | 962 | 1416 | 36232 | 18673 |
| free-hand line + 2 px dark edge (glow) | 137.3 | 225.7 | 133 | 3342 | 5640 | 134520 | 4794 |
| blob 12 anchors, 600 px, stroke + fill | 202.3 | 306.8 | 159 | 1611 | 2089 | 57288 | 1763 |
| mask: ellipse 800x600, feather 20+20 | 93.4 | 145.9 | 128 | 998 | 1518 | 38176 | 622 |
| mask: same, unified soft edge (field 128) | 18136.7 | 19075.8 | 128 | 476 | 474 | 66688 (12870 texels) | 733 |
| mask: same, unified, field 256 | 74613.9 | 79012.1 | 128 | 476 | 474 | 216448 (50310 texels) | 733 |
| picture in a blob, 600 px | 94.0 | 131.4 | 117 | 1185 | 1539 | 42168 | 1432 |
| same blob at zoom 4 (tolerance in screen px) | 51.6 | 74.7 | 231 | 948 | 1422 | 36024 | 1350 |

200 themed buttons (40 sizes; fill, 1 px curve, raise bevel), none cached: 9.62 ms, 4304 kB of meshes.
