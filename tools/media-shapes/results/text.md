# Markdown flowed into shapes (ms-text)

Parley 0.14 (shaping with HarfRust, line breaking with a width and x per line), outlines from draw-core, one thread, release build. Times: median / p95 of 200 runs, ms.

| Text | Shaping (build) | Wrap in a rectangle | Flow into a shape | Lines | Flow, centred vertically |
|---|---|---|---|---|---|
| bubble, 12 words | 0.016 / 0.017 | 0.001 / 0.001 | 0.008 / 0.008 | 3 | 0.087 / 0.089 |
| note, 80 words | 0.065 / 0.070 | 0.005 / 0.005 | 0.028 / 0.056 | 10 | 0.164 / 0.292 |
| long note, 2,000 words | 1.744 / 3.156 | 0.093 / 0.095 | 0.239 / 0.445 | 76 | 1.202 / 2.315 |

Fitting the font size to the bubble (12 tries of a binary search, no reshaping: the shape is scaled instead of the text): 0.176 / 0.191 ms; the largest size that fits is 34.0 px.
The same search rebuilding (reshaping) the text at each size: 0.379 / 0.422 ms.

The note (80 words) in a bubble resized every frame for 240 frames, outline flattened and text flowed again, centred: 0.167 / 0.318 ms, at most 0.336 ms.

Text that fits in an ellipse 340 x 400 at 15 px: 629 characters flowed into the ellipse, 348 in the inscribed rectangle (81 % more in the ellipse).
