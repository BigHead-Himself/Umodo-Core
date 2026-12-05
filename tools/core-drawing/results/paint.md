# Painting on the processor: Drawdoo's Skia paths vs draw-core's meshes drawn by Skia

drawdoo --bench-paint (Umodo-Drawdoo worktree, release), full frames of four of the user's drawdoos (copies), median and p95 of 60 frames:

- 25 objects / 27 shapes, 1532x875 px: Drawdoo's Skia paths 7.73 ms (p95 13.29), one object changed 8.16 ms (p95 11.20); draw-core meshes drawn by Skia 10.13 ms (p95 15.16), one shape tessellated again 10.08 ms (p95 16.17)
- 22 objects / 22 shapes, 1864x870 px: Drawdoo's Skia paths 7.31 ms (p95 10.16), one object changed 7.87 ms (p95 11.45); draw-core meshes drawn by Skia 12.96 ms (p95 18.81), one shape tessellated again 10.06 ms (p95 20.05)
- 8 objects / 9 shapes, 908x902 px: Drawdoo's Skia paths 4.59 ms (p95 5.51), one object changed 4.11 ms (p95 7.67); draw-core meshes drawn by Skia 5.59 ms (p95 6.31), one shape tessellated again 4.71 ms (p95 6.93)
- 15 objects / 15 shapes, 1105x841 px: Drawdoo's Skia paths 2.29 ms (p95 3.68), one object changed 2.14 ms (p95 2.40); draw-core meshes drawn by Skia 2.44 ms (p95 2.70), one shape tessellated again 2.12 ms (p95 2.54)
