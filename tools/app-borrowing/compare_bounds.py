"""Compares the bounds of every drawdoo object as two versions of drawdoo-core
compute them (from `ab-drawdoo --dump new.json` and `old-reader old.json`),
split by whether the file was written before the installed Drawdoo was built."""
import datetime
import glob
import json
import os
import sys

old = {(f, i): b for f, i, b in json.load(open(sys.argv[1]))}
new = {(f, i): b for f, i, b in json.load(open(sys.argv[2]))}
mtime = {os.path.basename(p): os.path.getmtime(p) for p in glob.glob(r"O:\Mindoos\Drawdoos\**\drawdoo-*.json", recursive=True) if ".ops" not in p}
built = os.path.getmtime(os.path.expandvars(r"%LOCALAPPDATA%\Umodo\Drawdoo\drawdoo.exe"))
print("installed Drawdoo built", datetime.datetime.fromtimestamp(built).isoformat(timespec="minutes"))
groups = {"written before": [], "written after": []}
for k in sorted(set(old) & set(new)):
    d = max(abs(a - b) for a, b in zip(old[k], new[k]))
    groups["written after" if mtime.get(k[0], 0) >= built else "written before"].append(d)
for g, v in groups.items():
    print(f"{g}: {len(v)} objects; bounds differ by more than 2 px: {sum(d > 2 for d in v)}, 10 px: {sum(d > 10 for d in v)}, 50 px: {sum(d > 50 for d in v)}; largest {max(v, default=0):.0f} px")
