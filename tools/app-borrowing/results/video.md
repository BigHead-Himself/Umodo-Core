# Video frames from another program to the shell

Each frame: the shell asks, the producing program sends it, the shell has it in its memory. Median / p90 per frame, then frames per second when asked back to back.

| Frame | Size | Pipe: frame in the shell's memory (ms) | Pipe fps | Shared memory: frame ready (ms) | + copy out (ms) | Shared memory fps | Upload to the graphics card (median / p90 ms) |
|---|---|---|---|---|---|---|---|
| 472x270 | 0.5 MB | 0.17 / 0.20 | 4648 | 0.035 / 0.038 | 0.02 | 11254 | 0.37 / 0.39 |
| 960x540 | 2.1 MB | 0.36 / 0.43 | 2414 | 0.097 / 0.141 | 0.15 | 3025 | 1.00 / 1.02 |
| 1920x1080 | 8.3 MB | 1.92 / 2.57 | 465 | 0.580 / 0.820 | 0.66 | 697 | 3.32 / 3.46 |
| 3840x2160 | 33.2 MB | 9.84 / 10.70 | 91 | 2.625 / 3.089 | 2.63 | 149 | 12.40 / 12.46 |

Graphics card: NVIDIA GeForce RTX 3060 (Vulkan). One upload = `queue.write_texture` of the whole frame, submitted and waited for.
