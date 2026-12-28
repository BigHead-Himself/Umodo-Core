"""New names for files, with the day they were changed in front. It only says them; nothing is renamed."""
import datetime
import json
import sys
from pathlib import Path

given = json.load(sys.stdin)
folder = Path(given["folder"])
pattern = given.get("pattern", "{day} {name}")

out = []
for path in sorted(p for p in folder.iterdir() if p.is_file())[: int(given.get("most", 20))]:
    day = datetime.date.fromtimestamp(path.stat().st_mtime).isoformat()
    out.append(pattern.format(day=day, name=path.name))
print(json.dumps({"names": out}))
