# Tessellation speed (release build, one thread, x86_64)

| Shape and looks | Median us | p95 us | Samples | Corners (vertices) | Triangles | Bytes (meshes + fields) |
|---|---|---|---|---|---|---|
| button 200x40: fill | 22.2 | 27.7 | 20 | 124 | 122 | 3944 |
| button: fill, no anti-aliasing | 17.2 | 18.9 | 20 | 124 | 122 | 3944 |
| button: fill + 1 px curve | 36.0 | 59.2 | 20 | 332 | 434 | 11848 |
| button: fill + raise bevel | 39.0 | 54.9 | 20 | 384 | 538 | 14136 |
| button: fill + sink bevel | 39.4 | 54.1 | 20 | 384 | 538 | 14136 |
| button: fill + glow 12 | 34.4 | 53.2 | 20 | 436 | 642 | 16424 |
| button: fill gradient (colours at the corners) | 25.8 | 28.0 | 26 | 142 | 140 | 4520 |
| button: fill gradient (computed texture) | 1266.7 | 1795.2 | 26 | 142 | 140 | 13996 (2369 texels) |
| button: everything | 89.0 | 128.1 | 26 | 1012 | 1532 | 38624 |
| button: 6 px tube curve | 59.4 | 118.2 | 20 | 592 | 954 | 23288 |
| free-hand line, 30 anchors, 1200 px | 82.4 | 107.2 | 133 | 966 | 1422 | 36384 |
| free-hand line, 120 anchors, 1600 px | 83.2 | 115.8 | 141 | 962 | 1416 | 36232 |
| free-hand line + 2 px dark edge (glow) | 157.8 | 246.1 | 133 | 3342 | 5640 | 134520 |
| blob 12 anchors, 600 px, stroke + fill | 150.0 | 221.4 | 159 | 1611 | 2089 | 57288 |
| mask: ellipse 800x600, feather 20+20 | 96.6 | 153.1 | 128 | 998 | 1518 | 38176 |
| mask: same, unified soft edge (field 128) | 20189.8 | 23348.9 | 128 | 476 | 474 | 66688 (12870 texels) |
| mask: same, unified, field 256 | 80230.0 | 90319.3 | 128 | 476 | 474 | 216448 (50310 texels) |
| picture in a blob, 600 px | 100.6 | 150.6 | 117 | 1185 | 1539 | 42168 |
| same blob at zoom 4 (tolerance in screen px) | 57.5 | 98.8 | 231 | 948 | 1422 | 36024 |

200 themed buttons (40 sizes; fill, 1 px curve, raise bevel), none cached: 10.54 ms, 4304 kB of meshes.
