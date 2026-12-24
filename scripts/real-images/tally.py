#!/usr/bin/env python3
"""tally.py RESULTS [only-diffs]: one line per image from a results file, then the
first differing lines (control characters shown escaped)."""
import re, sys
txt = open(sys.argv[1], encoding="utf-8", errors="replace").read()
for line in txt.split("\n"):
    m = re.match(r"^(\w+): (.*)", line)
    if m and not line.startswith("  "):
        rest = m.group(2)
        ok = re.search(r"exact=(\d+) mismatch=0 lamfat_extra=0", rest)
        if ok and len(sys.argv) > 2:
            continue
        print(m.group(1) + ": " + rest[:150].encode("unicode_escape").decode())
    elif line.startswith("  ") and not line.startswith("   fsck"):
        print("    " + line.strip()[:170].encode("unicode_escape").decode())
