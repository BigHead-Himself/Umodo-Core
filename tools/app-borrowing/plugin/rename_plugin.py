"""A plugin that only describes and answers (angle 1): the shell draws its
panel section; this program receives commands as JSON lines on standard input
and answers with the values its described parts are bound to."""

import json
import sys
import time


def main() -> None:
    out = sys.stdout
    out.write(json.dumps({"ready": True}) + "\n")
    out.flush()
    for line in sys.stdin:
        msg = json.loads(line)
        call = msg.get("call")
        if call == "rename.preview":
            args = msg["args"]
            rows = [args["pattern"].replace("{name}", f).replace("{n}", str(i + 1)) for i, f in enumerate(args["files"])]
            out.write(json.dumps({"id": msg["id"], "set": {"preview_rows": rows}}) + "\n")
        elif call == "hang":
            time.sleep(msg["args"]["seconds"])
            out.write(json.dumps({"id": msg["id"], "set": {"done": True}}) + "\n")
        elif call == "quit":
            break
        out.flush()


main()
