# umodo doo
# name: Fails
# outputs:
#   - { name: text }
import sys

sys.stderr.write("something went wrong\n")
sys.exit(3)
