# The prototype's Flexible UI with a theme made of drawdoos

- Frames of the starter layout (egui's work, no GPU), median / p95: plain 0.17 / 0.19 ms; themed 0.22 / 0.25 ms.
- The first themed frame: 0.2 ms; looks made then: 11 (0.8 ms in draw-core), 128 kB of triangles kept.
- Then each frame: 15 looks from the cache, 0 made; 6780 triangles painted per frame.
