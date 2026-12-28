"""Says how large a picture becomes when it has to fit into a certain width."""
import json
import struct
import sys
from pathlib import Path


def size(path):
    """Width and height of a PNG file."""
    head = Path(path).read_bytes()[:24]
    if head[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"{Path(path).name} is not a PNG file")
    return struct.unpack(">II", head[16:24])


given = json.load(sys.stdin)
wide, high = size(given["file"])
to = int(given.get("width", 1200))
if given.get("never-larger", True):
    to = min(to, wide)
print(json.dumps({"width": to, "height": round(high * to / wide)}))
