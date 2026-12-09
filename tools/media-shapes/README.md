# media-shapes: media inside draw-core shapes (research, 2026-12-09)

Tests for the note `N-ALL\UMOD\Research\Media in shapes - Drawdoo, Curator and Ideator boxes.md`. Workspace member
(shares `target\` with the Umodo crates). Branch `research-media-in-shapes` (from `research-core-drawing-service`,
whose draw-core modules it uses).

| Program | What it measures | Result |
|---|---|---|
| `ms-text` | Markdown (pulldown-cmark) laid out by Parley 0.14 and flowed into closed shapes: a width and x per line from the shape's outline; centring, fitting the font size, concave shapes (three ways to take a split band) | `results/text.md`, `text-in-shapes.png` |
| `ms-gpu` | wgpu (DX12): video frames uploaded as RGBA and NV12; a frame drawn in a feathered draw-core shape vs a rectangle vs a Curator-style mask texture; 16 small videos; Ideator boxes holding live views clipped by scissor, rounded rectangle per pixel, stencil, offscreen texture | `results/gpu.md`, `gpu-figure.png` (`MS_FRAME=<raw RGBA 1920x1080>` puts a real frame in the figure) |
| `ms-share` | A frame shared between two programs on the GPU (D3D12 shared texture + shared fence, opened through wgpu's hal layer): the producer stands in for Curator, the consumer for the core | `results/share.md` |
| `ms-overlay` | A video in a drawdoo on the desktop as Drawdoo draws today: a layered window over the screen, a processor bitmap, UpdateLayeredWindowIndirect with a dirty rectangle (drawn at 1 % opacity: nothing shows) | `results/overlay.md` |
| `ms-boxes` | Ideator boxes as draw-core shapes: making the meshes of 1,000 and 5,000 boxes per zoom, one thread and all | `results/boxes.md` |
| `decode-bench.sh` | ffmpeg decoding 1 to 16 videos at once (NVDEC, D3D11VA, processor; 1080p H.264, 4K H.264 and HEVC) | `results/decode.md` |

## Build and run

```
cargo build --release -p media-shapes
target\release\ms-text tools\media-shapes\results
target\release\ms-gpu tools\media-shapes\results
target\release\ms-share tools\media-shapes\results
target\release\ms-overlay tools\media-shapes\results
target\release\ms-boxes tools\media-shapes\results
bash tools/media-shapes/decode-bench.sh <folder with h264_1080.mp4 h264_2160.mp4 hevc_2160.mp4> tools/media-shapes/results/decode.md
```

The clips for `decode-bench.sh` were made from one of the user's own renders with `h264_nvenc` / `hevc_nvenc`
(20 s, 30 fps; 1080p 8 Mb/s, 4K H.264 40 Mb/s, 4K HEVC 25 Mb/s); they are not in the repository.

## Notes

- Parley's `MaxHeightExceeded` reports the current run's line height, not the line box's (runs of other fonts on
  one baseline make the box taller), so `flow.rs` grows its guess until the line fits.
- wgpu-hal 30's DX12 queue has `add_wait_fence` / `add_signal_fence` for fences of other APIs or programs, and
  `Device::texture_from_raw` + `create_texture_from_hal` wrap a shared `ID3D12Resource`.
