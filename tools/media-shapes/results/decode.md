# Decoding several videos at once (decode-bench.sh)

Each clip: 20 s, 30 frames a second (600 frames), made from one of the user's own renders. All copies start together; wall time until the last ends. ffmpeg 2025-10-19-git-dc39a576ad-full_build-www.gyan.dev.

| Decoding | Videos at once | Wall ms | Frames a second in all | Per video |
|---|---|---|---|---|
| 1080p H.264, NVDEC, frames stay on the card | 1 | 1129 | 531 | 531 |
| 1080p H.264, NVDEC, frames stay on the card | 4 | 3489 | 687 | 171 |
| 1080p H.264, NVDEC, frames stay on the card | 8 | 6804 | 705 | 88 |
| 1080p H.264, NVDEC, frames stay on the card | 16 | 13432 | 714 | 44 |
| 1080p H.264, D3D11VA (Windows' own), frames stay on the card | 1 | 1387 | 432 | 432 |
| 1080p H.264, D3D11VA (Windows' own), frames stay on the card | 4 | 4085 | 587 | 146 |
| 1080p H.264, D3D11VA (Windows' own), frames stay on the card | 8 | 7704 | 623 | 77 |
| 1080p H.264, NVDEC, copied to memory as RGBA | 1 | 1555 | 385 | 385 |
| 1080p H.264, NVDEC, copied to memory as RGBA | 4 | 4705 | 510 | 127 |
| 1080p H.264, NVDEC, copied to memory as RGBA | 8 | 9497 | 505 | 63 |
| 1080p H.264, processor only | 1 | 1968 | 304 | 304 |
| 1080p H.264, processor only | 4 | 5086 | 471 | 117 |
| 4K H.264, NVDEC, on the card | 1 | 3537 | 169 | 169 |
| 4K H.264, NVDEC, on the card | 2 | 6586 | 182 | 91 |
| 4K H.264, NVDEC, on the card | 4 | 12679 | 189 | 47 |
| 4K HEVC, NVDEC, on the card | 1 | 1641 | 365 | 365 |
| 4K HEVC, NVDEC, on the card | 2 | 3031 | 395 | 197 |
| 4K HEVC, NVDEC, on the card | 4 | 5811 | 413 | 103 |
| 4K HEVC, NVDEC, copied to memory as RGBA | 1 | 4866 | 123 | 123 |
| 4K HEVC, NVDEC, copied to memory as RGBA | 2 | 8818 | 136 | 68 |
| 4K HEVC, processor only | 1 | 7372 | 81 | 81 |
