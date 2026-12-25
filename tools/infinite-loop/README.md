# infinite-loop: zooming out of Umodo forever

The loop: the live screen is replaced by a picture of itself, the picture shrinks into a box of a canvas or a stak, one navigates there, and that screen becomes the next picture. This program does it without a window, with the real `umodo-shell` and simplified canvas and stak pages. It answers two questions: can the switch from the live screen to its picture be seen, and does the loop grow.

```sh
cargo run --release --manifest-path tools/infinite-loop/Cargo.toml -- film.mp4    # needs ffmpeg; without a file name it only prints the numbers
```

- `src/scenes.rs`: the canvas, the stak, and the drawing that runs out of the window
- `src/gpu.rs`: layers, pictures and comparing them, on wgpu
- `src/main.rs`: the story, the numbers and the film

Results: [2026-12-25](results/2026-12-25.md). The other half, a canvas that stays in place while its window is dragged, is in `tools/linux-companion` (`ulp lock`).
