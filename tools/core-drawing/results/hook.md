# The core's input path: contexts, a real hook, Drawdoo's menu

## 1. Contexts the core tests itself (it holds the drawings)

All the user's drawdoos at once (261 shapes, 1846 anchors, 9710 straight pieces of curve, 150 closed shapes), 100,000 random pointer places:

| Context | Every shape tried (µs per event) | With a 32 px grid (µs) |
|---|---|---|
| A point within 12 px (a context block's slider) | 10.03 | 0.078 (19189 hits; grid agrees: true) |
| The curve within 6 px | 68.82 | 0.268 |
| Inside a closed shape (bounds first) | 0.22 (93233 hits) | |

The grids took 0.70 ms to build (again when the drawing changes, or only the changed shapes' cells).

## 2. A real keyboard hook in the core, Drawdoo in another program

- 200 key events: SendInput to the core's hook 0.040 ms median (0.170 p95, 0.333 max); hook to Drawdoo's Done (handed over by the core's loop, Drawdoo's editor, its answer) 0.049 ms median (0.105 p95, 0.276 max).
- The hook's own time per event (the decision from the core's state, handing the key to the core's loop): 0.6 µs on average, 7.3 µs at most.
- Drawdoo's looks menu (3 items, declared by Drawdoo once at the start): the core opened it 20 times without asking Drawdoo: hook to menu triangles ready 0.239 ms median (0.316 max), 0.258 ms from the key sent; 4 shapes, 2720 triangles, drawn with the theme each time (no cache).
- An item chosen (Glitch): command to Drawdoo and its Done 0.029 ms median (0.071 max).
- Drawdoo frozen 3 s: 344 key events meanwhile; the hook took 0.3 µs on average (4.6 µs at most), never waiting; 82 went to Drawdoo's queue before the watchdog gave the input back after 260 ms, 262 passed to the system after it; Drawdoo answered again after 3008 ms and got the input back.
