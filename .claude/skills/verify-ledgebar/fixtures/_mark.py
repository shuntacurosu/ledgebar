import os
import sys
import time

with open(sys.argv[1], "w", encoding="utf-8") as f:
    f.write(f"{os.environ['VAR_MARK']} {time.time()}\n")
