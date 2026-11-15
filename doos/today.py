# umodo doo
# name: Today
# inputs:
#   - { name: format, type: text, default: "%Y-%m-%d" }
# outputs:
#   - { name: text, type: text }
import datetime
import json
import sys

inputs = json.load(sys.stdin)
print(json.dumps({"text": datetime.date.today().strftime(inputs.get("format") or "%Y-%m-%d")}))
