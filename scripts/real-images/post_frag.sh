#!/bin/bash
# Run as root with MNT set: fill with small files, delete alternate ones, write big files into the holes.
python3 -I - <<'PY'
import os, random, subprocess
m = os.environ["MNT"]
r = random.Random(7)
os.makedirs(m + "/frag", exist_ok=True)
for i in range(1500):
    open("%s/frag/s%04d.bin" % (m, i), "wb").write(r.randbytes(8192))
for i in range(0, 1500, 2):
    os.remove("%s/frag/s%04d.bin" % (m, i))
for name, size in (("big6.bin", 6 << 20), ("big9.bin", 9 << 20), ("mid1.bin", 1 << 20)):
    open(os.path.join(m, "frag", name), "wb").write(r.randbytes(size))
os.sync()
for name in ("big6.bin", "big9.bin", "mid1.bin"):
    out = subprocess.run(["filefrag", os.path.join(m, "frag", name)], capture_output=True, text=True).stdout.strip()
    print("FRAG", out.split("/")[-1])
PY
