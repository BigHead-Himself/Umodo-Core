# Tessellation speed (release build, one thread, x86_64)

| Shape and looks | Median us | p95 us | Samples | Corners (vertices) | Triangles | Bytes (meshes + fields) |
|---|---|---|---|---|---|---|
| button 200x40: fill | 23.3 | 48.3 | 20 | 124 | 122 | 3944 |
| button: fill, no anti-aliasing | 17.1 | 26.8 | 20 | 124 | 122 | 3944 |
| button: fill + 1 px curve | 41.5 | 76.4 | 20 | 332 | 434 | 11848 |
| button: fill + raise bevel | 40.9 | 53.6 | 20 | 384 | 538 | 14136 |
| button: fill + sink bevel | 38.8 | 52.4 | 20 | 384 | 538 | 14136 |
| button: fill + glow 12 | 34.8 | 40.0 | 20 | 436 | 642 | 16424 |
| button: fill gradient (field) | 1350.7 | 1445.7 | 26 | 142 | 140 | 13996 (2369 texels) |
| button: everything | 1355.8 | 1515.3 | 26 | 1012 | 1532 | 48100 (2369 texels) |
| button: 6 px tube curve | 44.7 | 63.7 | 20 | 592 | 954 | 23288 |
| free-hand line, 30 anchors, 1200 px | 68.7 | 87.1 | 133 | 966 | 1422 | 36384 |
| free-hand line, 120 anchors, 1600 px | 66.8 | 90.9 | 141 | 962 | 1416 | 36232 |
| free-hand line + 2 px dark edge (glow) | 200.4 | 257.8 | 133 | 3342 | 5640 | 134520 |
| blob 12 anchors, 600 px, stroke + fill | 132.0 | 165.8 | 159 | 1611 | 2089 | 57288 |
| mask: ellipse 800x600, feather 20+20 | 96.2 | 157.0 | 128 | 998 | 1518 | 38176 |
| mask: same, unified soft edge (field 128) | 18842.5 | 22184.6 | 128 | 476 | 474 | 66688 (12870 texels) |
| mask: same, unified, field 256 | 76023.4 | 86982.7 | 128 | 476 | 474 | 216448 (50310 texels) |
| picture in a blob, 600 px | 101.7 | 130.3 | 117 | 1185 | 1539 | 42168 |
| same blob at zoom 4 (tolerance in screen px) | 54.8 | 87.7 | 231 | 948 | 1422 | 36024 |

200 themed buttons (40 sizes; fill, 1 px curve, raise bevel), none cached: 10.62 ms, 4304 kB of meshes.
