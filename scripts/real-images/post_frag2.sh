#!/bin/bash
python3 -I - <<'PY'
import os, random, subprocess
m = os.environ["MNT"]
r = random.Random(9)
os.makedirs(m + "/frag", exist_ok=True)
n = 0
try:
    while True:
        open("%s/frag/s%05d.bin" % (m, n), "wb").write(r.randbytes(1024)); n += 1
except OSError:
    pass
for i in range(0, n, 2):
    os.remove("%s/frag/s%05d.bin" % (m, i))
os.sync()
big = r.randbytes(3 << 20)
open(os.path.join(m, "frag", "big3.bin"), "wb").write(big)
os.sync()
out = subprocess.run(["filefrag", os.path.join(m, "frag", "big3.bin")], capture_output=True, text=True).stdout.strip()
print("FRAG files=%d %s" % (n, out.split("/")[-1]))
PY
