"""Five colors that go together, made from one."""
import colorsys
import json
import sys

STEPS = {
    "neighbors": [-0.08, -0.04, 0, 0.04, 0.08],
    "opposites": [0, 0.02, 0.5, 0.52, 0.48],
    "thirds": [0, 0.333, 0.667, 0.05, 0.38],
    "shades": [0, 0, 0, 0, 0],
}

given = json.load(sys.stdin)
color = given.get("color", "#2f9e8f").lstrip("#")
r, g, b = (int(color[i:i + 2], 16) / 255 for i in (0, 2, 4))
h, l, s = colorsys.rgb_to_hls(r, g, b)

out = {}
for n, step in enumerate(STEPS[given.get("kind", "neighbors")]):
    light = l if given.get("kind") != "shades" else 0.18 + 0.16 * n
    rgb = colorsys.hls_to_rgb((h + step) % 1, light, s)
    out[f"color-{n + 1}"] = "#" + "".join(f"{round(c * 255):02x}" for c in rgb)
print(json.dumps(out))
