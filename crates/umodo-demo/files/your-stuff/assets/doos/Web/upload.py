"""Puts a file on a server. There is no server in this example, so it always fails."""
import json
import sys
from pathlib import Path


def send(path, to):
    print(f"Sending {Path(path).name} to {to}", file=sys.stderr)
    raise ConnectionError(f"{to} doesn't answer")


given = json.load(sys.stdin)
send(given["file"], given.get("to", "files.example.org"))
print(json.dumps({"link": "https://files.example.org/1"}))
