# The core with draw-core as a service, and a thin Drawdoo in another program

Closed loop: the core sends one input, Drawdoo handles it and sends what changed (canonical shapes, its marks), then Done; the core takes the shapes and draws the drawing (cached meshes, changed ones made again). Release builds, this PC.

### A. A new drawing (files written on the core's loop): 412 inputs (lines, rectangles, free-hand circles, arrows, point drags, wheel), all handled in 0.06 s

| Input | Count | From the core back to its drawing (median / p95 / max ms) | Drawdoo's part (median ms) | Core: shapes taken and drawn (median ms) | Bytes from Drawdoo (median) |
|---|---|---|---|---|---|
| MoveInGesture | 336 | 0.07 / 0.23 / 0.38 | 0.011 | 0.019 | 454 |
| Move | 16 | 0.11 / 0.28 / 0.28 | 0.072 | 0.005 | 2344 |
| Button | 34 | 0.09 / 6.66 / 6.73 | 0.035 | 0.019 | 454 |
| Key | 14 | 0.06 / 0.21 / 0.21 | 0.017 | 0.005 | 34 |
| Wheel | 12 | 0.03 / 0.05 / 0.05 | 0.003 | 0.004 | 48 |

Slowest: Button 6.73 ms (Drawdoo 5.16, core 0.24, 13663 bytes); Button 6.66 ms (Drawdoo 4.96, core 0.19, 13691 bytes); Button 1.53 ms (Drawdoo 0.12, core 0.20, 3947 bytes); Button 1.53 ms (Drawdoo 0.11, core 0.19, 3982 bytes); Button 1.44 ms (Drawdoo 0.09, core 0.04, 1216 bytes); Button 1.44 ms (Drawdoo 0.11, core 0.06, 1214 bytes).

Shapes in the drawing: 13; tessellated 252 times, 2878 cache hits, 9.7 ms tessellating in all; rejected shapes: 0. Commits: 13, 1.05 ms of the core's loop each.

### A. A new drawing (files written by a thread of their own): 412 inputs (lines, rectangles, free-hand circles, arrows, point drags, wheel), all handled in 0.04 s

| Input | Count | From the core back to its drawing (median / p95 / max ms) | Drawdoo's part (median ms) | Core: shapes taken and drawn (median ms) | Bytes from Drawdoo (median) |
|---|---|---|---|---|---|
| MoveInGesture | 336 | 0.06 / 0.16 / 0.29 | 0.011 | 0.014 | 455 |
| Move | 16 | 0.08 / 0.19 / 0.19 | 0.053 | 0.004 | 2344 |
| Button | 34 | 0.07 / 4.08 / 4.20 | 0.022 | 0.013 | 467 |
| Key | 14 | 0.04 / 0.18 / 0.18 | 0.011 | 0.004 | 34 |
| Wheel | 12 | 0.03 / 0.04 / 0.04 | 0.004 | 0.005 | 33 |

Slowest: Button 4.20 ms (Drawdoo 3.76, core 0.19, 13703 bytes); Button 4.08 ms (Drawdoo 3.80, core 0.14, 13663 bytes).

Shapes in the drawing: 13; tessellated 252 times, 2878 cache hits, 6.9 ms tessellating in all; rejected shapes: 0. Commits: 13, 0.05 ms of the core's loop each.

### A2. The same inputs over the user's largest drawdoo (27 shapes at the start), all handled in 0.04 s

| Input | Count | From the core back to its drawing (median / p95 / max ms) | Drawdoo's part (median ms) | Core: shapes taken and drawn (median ms) | Bytes from Drawdoo (median) |
|---|---|---|---|---|---|
| MoveInGesture | 336 | 0.08 / 0.18 / 0.25 | 0.024 | 0.020 | 2815 |
| Move | 16 | 0.08 / 2.43 / 2.43 | 0.030 | 0.008 | 4640 |
| Button | 34 | 0.07 / 4.31 / 4.42 | 0.033 | 0.019 | 458 |
| Key | 14 | 0.05 / 0.14 / 0.14 | 0.016 | 0.009 | 34 |
| Wheel | 12 | 0.03 / 0.04 / 0.04 | 0.006 | 0.008 | 34 |

Slowest: Button 4.42 ms (Drawdoo 4.16, core 0.16, 14168 bytes); Button 4.31 ms (Drawdoo 4.04, core 0.17, 19043 bytes); Move 2.43 ms (Drawdoo 0.24, core 2.12, 62 bytes).

### B. Drawdoo killed mid-gesture

- Before the kill: 2 finished lines in the drawing, a third being drawn (1 preview shape(s)).
- The core noticed the end of Drawdoo's output 23.8 ms after the kill; it dropped 1 preview(s) and Drawdoo's marks; the drawing is exactly the one before the gesture; drawn again in 0.04 ms.
- On disk (written at each commit): 2 shapes.
- Restarted, snapshot sent, first input handled: yes in 4 ms (start of the program included). A new line after it: drawn; shapes now 3.

### C. Drawdoo frozen for 3 s mid-gesture

- The core kept drawing: 246 frames, each 0.003 ms median, 0.008 ms p95, 0.019 ms at most (it never waits for an app).
- The watchdog took the input back from Drawdoo after 262 ms without an answer; 168 frames' worth of input went to the system meanwhile; Drawdoo's preview and marks were dropped.
- Drawdoo answered again after 3003 ms; resynced by a snapshot; next input handled: yes.

### D. Two apps writing one drawing

- Drawdoo drew 3 lines (its own ids), a second app put 3 shapes with the same local ids: 6 shapes, 6 distinct ids (each app's number in the top 16 bits of the id).
