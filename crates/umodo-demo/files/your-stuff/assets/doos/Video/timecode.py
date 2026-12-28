"""The number of a frame as a timecode: 1450 at 24 a second is 00:01:00:10."""
import json
import sys

given = json.load(sys.stdin)
rate = int(given.get("rate", 24))
frame = int(given.get("frame", 1450))
seconds, rest = divmod(frame, rate)
print(json.dumps({"time": f"{seconds // 3600:02}:{seconds // 60 % 60:02}:{seconds % 60:02}:{rest:02}"}))
