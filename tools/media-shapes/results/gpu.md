# Media in shapes on the graphics card (ms-gpu)

NVIDIA GeForce RTX 3060 (Dx12); canvas 1920 x 1080, RGBA8; GPU times from timestamp queries around each pass, wall times include submitting and waiting. Medians (p95) of the runs.

## A. One video frame per display frame

### Upload (the frame reaches the graphics card)

| Frame | Bytes | write_texture (CPU copy) | Upload, submitted and waited for (wall) |
|---|---|---|---|
| 1920 x 1080 RGBA | 8.3 MB | 0.64 (0.83) ms | 3.64 (3.86) ms |
| 1920 x 1080 NV12 (two planes) | 3.1 MB | 0.28 (0.36) ms | 1.62 (1.69) ms |
| 3840 x 2160 RGBA | 33.2 MB | 2.48 (2.97) ms | 13.47 (14.08) ms |
| 3840 x 2160 NV12 (two planes) | 12.4 MB | 0.95 (1.21) ms | 5.29 (5.58) ms |

### Drawing the frame (already on the card), 1280 x 720 on the canvas

| How | Source | Triangles | GPU per frame |
|---|---|---|---|
| rectangle (no clip) | 1920 x 1080 | 2 | 21.5 (21.7) µs |
| drawdoo shape, feathered (draw-core mesh) | 1920 x 1080 | 1688 | 20.5 (20.5) µs |
| rectangle x mask texture (Curator-style) | 1920 x 1080 | 2 | 23.7 (24.7) µs |
| rectangle, NV12 converted in the shader | 1920 x 1080 | 2 | 22.5 (22.7) µs |
| (the mask texture itself, rasterized once on the processor) | 1920 x 1080 | | 27 ms, once |
| **whole frame: upload + draw + wait**, drawdoo shape / Curator-style mask | 1920 x 1080 | | 3.72 (3.90) ms / 3.73 (3.83) ms |
| rectangle (no clip) | 3840 x 2160 | 2 | 26.6 (27.3) µs |
| drawdoo shape, feathered (draw-core mesh) | 3840 x 2160 | 1688 | 24.7 (25.6) µs |
| rectangle x mask texture (Curator-style) | 3840 x 2160 | 2 | 42.0 (43.2) µs |
| rectangle, NV12 converted in the shader | 3840 x 2160 | 2 | 36.9 (37.8) µs |
| (the mask texture itself, rasterized once on the processor) | 3840 x 2160 | | 115 ms, once |
| **whole frame: upload + draw + wait**, drawdoo shape / Curator-style mask | 3840 x 2160 | | 13.54 (14.12) ms / 13.57 (14.10) ms |

Sixteen videos of 480 x 270 in sixteen feathered drawdoo shapes, every frame new: upload + draw + wait 3.74 (4.30) ms; drawing alone on the GPU 62 (65) µs.

## B. Ideator boxes showing live views (another app's triangles), clipped to the box

Each box: a view of text-like triangles (a background and letters from a glyph atlas) running 30 % below and 10 % right of the box, so it must be clipped; the box's outline drawn by draw-core on top. GPU time of the whole canvas (all passes), CPU time to record the commands.

| Boxes | Letters in all | Clip | GPU per frame | Recording (CPU) | Offscreen textures |
|---|---|---|---|---|---|
| 20 of 370 x 250 | 10943 | scissor rectangle | 57 (60) µs | 0.01 ms |  |
| 20 of 370 x 250 | 10943 | rounded rectangle per pixel | 78 (78) µs | 0.01 ms |  |
| 20 of 370 x 250 | 10943 | stencil of a hand-drawn shape | 69 (71) µs | 0.01 ms |  |
| 20 of 370 x 250 | 10943 | offscreen + hand-drawn shape, drawn again every frame | 132 (134) µs | 0.02 ms | 7.4 MB |
| 20 of 370 x 250 | 10943 | offscreen + hand-drawn shape, content unchanged (cached) | 73 (74) µs | 0.01 ms | 7.4 MB |
| 100 of 170 x 96 | 31853 | scissor rectangle | 63 (70) µs | 0.03 ms |  |
| 100 of 170 x 96 | 31853 | rounded rectangle per pixel | 87 (89) µs | 0.04 ms |  |
| 100 of 170 x 96 | 31853 | stencil of a hand-drawn shape | 112 (113) µs | 0.05 ms |  |
| 100 of 170 x 96 | 31853 | offscreen + hand-drawn shape, drawn again every frame | 230 (232) µs | 0.13 ms | 6.5 MB |
| 100 of 170 x 96 | 31853 | offscreen + hand-drawn shape, content unchanged (cached) | 100 (102) µs | 0.04 ms | 6.5 MB |
