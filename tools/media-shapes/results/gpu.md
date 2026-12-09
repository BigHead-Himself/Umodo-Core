# Media in shapes on the graphics card (ms-gpu)

NVIDIA GeForce RTX 3060 (Dx12); canvas 1920 x 1080, RGBA8; GPU times from timestamp queries around each pass, wall times include submitting and waiting. Medians (p95) of the runs.

## A. One video frame per display frame

### Upload (the frame reaches the graphics card)

| Frame | Bytes | write_texture (CPU copy) | Upload, submitted and waited for (wall) |
|---|---|---|---|
| 1920 x 1080 RGBA | 8.3 MB | 0.68 (0.86) ms | 3.65 (3.93) ms |
| 1920 x 1080 NV12 (two planes) | 3.1 MB | 0.28 (0.37) ms | 1.61 (1.71) ms |
| 3840 x 2160 RGBA | 33.2 MB | 2.55 (3.24) ms | 13.53 (14.62) ms |
| 3840 x 2160 NV12 (two planes) | 12.4 MB | 1.02 (1.66) ms | 5.34 (6.13) ms |

### Drawing the frame (already on the card), 1280 x 720 on the canvas

| How | Source | Triangles | GPU per frame |
|---|---|---|---|
| rectangle (no clip) | 1920 x 1080 | 2 | 21.2 (21.5) µs |
| drawdoo shape, feathered (draw-core mesh) | 1920 x 1080 | 1688 | 20.3 (20.5) µs |
| rectangle x mask texture (Curator-style) | 1920 x 1080 | 2 | 23.7 (24.7) µs |
| rectangle, NV12 converted in the shader | 1920 x 1080 | 2 | 22.5 (22.7) µs |
| (the mask texture itself, rasterized once on the processor) | 1920 x 1080 | | 26 ms, once |
| **whole frame: upload + draw + wait**, drawdoo shape / Curator-style mask | 1920 x 1080 | | 3.73 (4.16) ms / 3.75 (4.04) ms |
| rectangle (no clip) | 3840 x 2160 | 2 | 26.6 (26.6) µs |
| drawdoo shape, feathered (draw-core mesh) | 3840 x 2160 | 1688 | 24.7 (25.4) µs |
| rectangle x mask texture (Curator-style) | 3840 x 2160 | 2 | 42.0 (43.2) µs |
| rectangle, NV12 converted in the shader | 3840 x 2160 | 2 | 36.9 (37.8) µs |
| (the mask texture itself, rasterized once on the processor) | 3840 x 2160 | | 112 ms, once |
| **whole frame: upload + draw + wait**, drawdoo shape / Curator-style mask | 3840 x 2160 | | 13.65 (14.59) ms / 13.72 (14.69) ms |

Sixteen videos of 480 x 270 in sixteen feathered drawdoo shapes, every frame new: upload + draw + wait 3.92 (4.60) ms; drawing alone on the GPU 62 (69) µs.

## B. Ideator boxes showing live views (another app's triangles), clipped to the box

Each box: a view of text-like triangles (a background and letters from a glyph atlas) running 30 % below and 10 % right of the box, so it must be clipped; the box's outline drawn by draw-core on top. GPU time of the whole canvas (all passes), CPU time to record the commands.

| Boxes | Letters in all | Clip | GPU per frame | Recording (CPU) | Offscreen textures |
|---|---|---|---|---|---|
| 20 of 370 x 250 | 10943 | scissor rectangle | 57 (58) µs | 0.01 ms |  |
| 20 of 370 x 250 | 10943 | rounded rectangle per pixel | 77 (78) µs | 0.01 ms |  |
| 20 of 370 x 250 | 10943 | stencil of a hand-drawn shape | 68 (73) µs | 0.01 ms |  |
| 20 of 370 x 250 | 10943 | offscreen + hand-drawn shape, drawn again every frame | 131 (133) µs | 0.02 ms | 7.4 MB |
| 20 of 370 x 250 | 10943 | offscreen + hand-drawn shape, content unchanged (cached) | 73 (75) µs | 0.01 ms | 7.4 MB |
| 100 of 170 x 96 | 31853 | scissor rectangle | 62 (65) µs | 0.03 ms |  |
| 100 of 170 x 96 | 31853 | rounded rectangle per pixel | 86 (88) µs | 0.03 ms |  |
| 100 of 170 x 96 | 31853 | stencil of a hand-drawn shape | 112 (113) µs | 0.05 ms |  |
| 100 of 170 x 96 | 31853 | offscreen + hand-drawn shape, drawn again every frame | 230 (234) µs | 0.11 ms | 6.5 MB |
| 100 of 170 x 96 | 31853 | offscreen + hand-drawn shape, content unchanged (cached) | 99 (101) µs | 0.03 ms | 6.5 MB |
