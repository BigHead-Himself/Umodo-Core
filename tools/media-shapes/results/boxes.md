# Ideator boxes as draw-core shapes (ms-boxes)

One canvas of boxes 240 x 150 (radius 12, a 2-unit outline, white fill). Making every box's meshes for one zoom, on one thread and on 12 threads. Medians of 9 runs.

| Boxes | Look | Zoom | One thread | 12 threads | Triangles | Mesh bytes |
|---|---|---|---|---|---|---|
| 1000 | plain | 0.25 | 42.4 ms | 13.4 ms | 434000 | 11.8 MB |
| 1000 | plain | 1 | 48.9 ms | 13.1 ms | 610000 | 16.7 MB |
| 1000 | plain | 4 | 88.1 ms | 24.1 ms | 1090000 | 29.8 MB |
| 1000 | bevel + glow | 0.25 | 72.2 ms | 16.3 ms | 1370000 | 34.5 MB |
| 1000 | bevel + glow | 1 | 94.9 ms | 23.8 ms | 1906000 | 48.1 MB |
| 1000 | bevel + glow | 4 | 178.1 ms | 42.9 ms | 3394000 | 85.6 MB |
| 1000 | hand-drawn blob | 0.25 | 43.7 ms | 11.1 ms | 534000 | 14.6 MB |
| 1000 | hand-drawn blob | 1 | 84.0 ms | 18.6 ms | 991000 | 27.1 MB |
| 1000 | hand-drawn blob | 4 | 122.5 ms | 32.1 ms | 1634000 | 44.8 MB |
| 5000 | plain | 1 | 263.3 ms | 66.5 ms | 3050000 | 83.4 MB |
| 5000 | bevel + glow | 1 | 477.8 ms | 125.7 ms | 9530000 | 240.4 MB |
| 5000 | hand-drawn blob | 1 | 450.7 ms | 110.8 ms | 4955000 | 135.6 MB |

A mesh kept from zoom 1 and only scaled: its anti-aliased fringe is 1 physical pixel at zoom 1, 4 pixels at zoom 4 (edges visibly soft), 0.25 at zoom 0.25 (edges stair-stepped). Making meshes again at each doubling or halving of the zoom (Chromium does the same with its raster scale during a pinch), the fringe stays between 0.71 and 1.41 pixels.
