# A video frame shared between two programs on the graphics card (ms-share)

NVIDIA GeForce RTX 3060 (Dx12). The producer (Curator's stand-in, a separate program) renders 60 frames a second into a D3D12 texture created shareable (heap flag SHARED, simultaneous access) and has the GPU signal a shared fence when each is done; the core (this program) opened both by name, makes its queue wait for the fence of the latest frame, then draws the texture inside a feathered drawdoo shape (draw-core mesh) on a 1920 x 1080 canvas and waits for the result. Nothing is copied between the programs. 300 core frames per size; medians (p95).

| Shared frame | Core frame: wait for the fence, draw, finish (wall) | Core pass on the GPU | From the producer's submit to the core's frame done | Frames shown / new frames | The frame shown is the one waited for |
|---|---|---|---|---|---|
| 1920 x 1080 | 1.16 (2.31) ms | 240 (254) µs | 1.99 (2.79) ms | 328 / 330 | |
| 1920 x 1080 (check: frames of one solid colour each) | | | | | 29 of 29 |
| 3840 x 2160 | 1.45 (3.78) ms | 177 (1038) µs | 2.35 (4.74) ms | 325 / 330 | |
| 3840 x 2160 (check: frames of one solid colour each) | | | | | 29 of 29 |
