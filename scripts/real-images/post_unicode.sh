#!/bin/bash
# Run as root with MNT set: creates names ext4 can't stage (more than 255 UTF-8 bytes, 255 UTF-16 units).
python3 -I - <<'PY'
import os
m = os.environ["MNT"]
os.makedirs(m + "/unicode", exist_ok=True)
for n in ["\u3042" * 100 + ".txt", "\u00e9" * 251 + ".txt", "\u00e9" * 255, "\U0001F600" * 100]:
    try:
        open(os.path.join(m, "unicode", n), "wb").write(("name of %d units\n" % len(n.encode("utf-16-le")) ).encode())
    except OSError as e:
        print("create failed", len(n), e)
PY
