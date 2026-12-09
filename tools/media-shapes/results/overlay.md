# Video in a drawdoo on the desktop: Drawdoo's see-through window (ms-overlay)

Primary screen 1920 x 1080. One layered window over the whole screen (WS_EX_LAYERED | TRANSPARENT | NOACTIVATE | TOPMOST), a 32-bit DIB, UpdateLayeredWindowIndirect with a dirty rectangle, as Drawdoo's `layers.rs` does. Per frame: copy through the shape's coverage (computed once), then the update. Medians (p95) of 150 frames, ms.

| Video on screen | Copy through the shape (processor) | UpdateLayeredWindowIndirect, dirty = the video | The same, whole window | Frame total |
|---|---|---|---|---|
| 480 x 270 | 0.24 (0.40) | 0.04 (0.13) | 0.82 (1.29) | 0.28 (0.48) |
| 960 x 540 | 0.95 (1.06) | 0.20 (0.34) | 0.65 (1.08) | 1.17 (1.33) |
| 1280 x 720 | 1.70 (1.83) | 0.35 (0.57) | 0.63 (1.04) | 2.09 (2.36) |
| 1920 x 1080 | 4.01 (4.21) | 0.87 (1.36) | 0.80 (1.19) | 4.89 (5.54) |
