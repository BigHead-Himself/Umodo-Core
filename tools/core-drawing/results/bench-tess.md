# Tessellation speed (release build, one thread, x86_64)

| Shape and looks | Median us | p95 us | Samples | Corners (vertices) | Triangles | Bytes (meshes + fields) |
|---|---|---|---|---|---|---|
| button 200x40: fill | 23.4 | 36.3 | 20 | 124 | 122 | 3944 |
| button: fill, no anti-aliasing | 19.5 | 26.4 | 20 | 124 | 122 | 3944 |
| button: fill + 1 px curve | 62.3 | 74.3 | 20 | 332 | 434 | 11848 |
| button: fill + raise bevel | 54.7 | 82.1 | 20 | 384 | 538 | 14136 |
| button: fill + sink bevel | 56.6 | 84.7 | 20 | 384 | 538 | 14136 |
| button: fill + glow 12 | 55.6 | 86.2 | 20 | 436 | 642 | 16424 |
| button: fill gradient (field) | 1251.9 | 1434.7 | 26 | 142 | 140 | 13996 (2369 texels) |
| button: everything | 1240.3 | 1345.8 | 26 | 1012 | 1532 | 48100 (2369 texels) |
| button: 6 px tube curve | 67.5 | 85.6 | 20 | 592 | 954 | 23288 |
| free-hand line, 30 anchors, 1200 px | 76.1 | 108.4 | 133 | 966 | 1422 | 36384 |
| free-hand line, 120 anchors, 1600 px | 114.8 | 179.1 | 141 | 962 | 1416 | 36232 |
| free-hand line + 2 px dark edge (glow) | 140.1 | 223.7 | 133 | 3342 | 5640 | 134520 |
| blob 12 anchors, 600 px, stroke + fill | 135.2 | 183.3 | 159 | 1611 | 2089 | 57288 |
| mask: ellipse 800x600, feather 20+20 | 72.8 | 109.2 | 128 | 998 | 1518 | 38176 |
| mask: same, unified soft edge (field 128) | 16186.2 | 18488.0 | 128 | 476 | 474 | 66688 (12870 texels) |
| mask: same, unified, field 256 | 63295.8 | 73393.5 | 128 | 476 | 474 | 216448 (50310 texels) |
| picture in a blob, 600 px | 112.2 | 117.9 | 117 | 1185 | 1539 | 42168 |
| same blob at zoom 4 (tolerance in screen px) | 57.5 | 83.3 | 231 | 948 | 1422 | 36024 |

200 themed buttons (40 sizes; fill, 1 px curve, raise bevel), none cached: 9.58 ms, 4304 kB of meshes.
