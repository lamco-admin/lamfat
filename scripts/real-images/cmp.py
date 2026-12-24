#!/usr/bin/env python3
"""cmp.py REF LAMFAT: compares the Linux oracle with lamfat's lines. Prints one
summary line (counts) and then up to 12 differences. Exit 0 when every entry
matches."""
import sys

def load(p):
    d = {}
    refused = None
    vol = ""
    for l in open(p, encoding="utf-8", errors="surrogateescape").read().split("\n"):
        if not l:
            continue
        if l.startswith("REFUSED"):
            refused = l
            continue
        if l.startswith("V\t"):
            vol = l[2:]
            continue
        f = l.split("\t")
        if len(f) < 2 or f[0] not in ("f", "d", "E"):
            continue
        d[(f[0] if f[0] == "E" else "x", f[1])] = l
    return d, refused, vol

ref, rr, _ = load(sys.argv[1])
lf, lr, vol = load(sys.argv[2])
if rr or lr:
    print("REFUSED linux=%r lamfat=%r" % (rr and rr[:100], lr and lr[:100]))
    sys.exit(0 if (rr and lr) else 2)
exact = sum(1 for k, v in ref.items() if lf.get(k) == v and k[0] != "E")
bad = [(k, v, lf.get(k)) for k, v in ref.items() if lf.get(k) != v]
extra = [k for k in lf if k not in ref]
files = sum(1 for v in ref.values() if v.startswith("f\t"))
dirs = sum(1 for v in ref.values() if v.startswith("d\t"))
print("entries=%d (files %d, dirs %d) exact=%d mismatch=%d lamfat_extra=%d | %s" % (len(ref), files, dirs, exact, len(bad), len(extra), vol))
for k, a, b in bad[:12]:
    print("  LINUX  ", a[:200]); print("  LAMFAT ", (b or "<missing>")[:200])
for k in extra[:6]:
    print("  EXTRA  ", lf[k][:200])
sys.exit(0 if not bad and not extra else 1)
