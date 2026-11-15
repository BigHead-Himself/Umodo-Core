# umodo doo
# name: Upper case
# inputs:
#   - { name: text, type: text, default: "" }
# outputs:
#   - { name: text, type: text }
import json
import sys

inputs = json.load(sys.stdin)
print(json.dumps({"text": str(inputs.get("text", "")).upper()}))
