#!/usr/bin/env python3
"""gen_tree.py DIR [--max-file BYTES] [--many N] [--deep N] [--root-files N]
Builds the content tree the audit images carry. Deterministic."""
import argparse, os, random

ap = argparse.ArgumentParser()
ap.add_argument("dir")
ap.add_argument("--max-file", type=int, default=32 << 20)
ap.add_argument("--many", type=int, default=5000)
ap.add_argument("--deep", type=int, default=100)
ap.add_argument("--root-files", type=int, default=0)
a = ap.parse_args()
rng = random.Random(1234)

def put(rel, size=None, data=None):
    p = os.path.join(a.dir, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    if data is None:
        data = rng.randbytes(size)
    with open(p, "wb") as f:
        f.write(data)

# BLS-style tree, as a bootloader meets it
put("EFI/BOOT/BOOTX64.EFI", 131072)
put("EFI/Linux/linux-6.12.122-1-amd64-unified-kernel-image.efi", min(3 << 20, a.max_file))
put("loader/loader.conf", data=b"timeout 5\ndefault debian-*\n")
for i in range(4):
    put("loader/entries/debian-6.12.%d-1.conf" % i, data=("title Debian %d\nlinux /vmlinuz-6.12.%d\n" % (i, i)).encode())
put("vmlinuz-6.12.122-1-amd64", min(2 << 20, a.max_file))

# every size class that fits
sizes = [0, 1, 11, 511, 512, 513, 1023, 1024, 1025, 4095, 4096, 4097, 8191, 8192, 8193, 32767, 32768, 32769,
         65535, 65536, 65537, (1 << 20) - 1, 1 << 20, (1 << 20) + 1, 5 << 20, 32 << 20]
for s in sizes:
    if s <= a.max_file:
        put("sizes/s%08d.bin" % s, s)

# names
names = [
    "README.TXT", "readme.txt", "ReadMe.Txt", "ABC.txt", "abc.TXT", "a b c.txt", "two  spaces.txt",
    "a.b.c.d.e", ".hidden-dot", "no_extension", "EXT.toolongextension", "UPPERCASE-LONGER-NAME.TXT",
    "plus+comma,semi;eq=brackets[].txt", "caf\u00e9.txt", "na\u00efve r\u00e9sum\u00e9.md",
    "\u65e5\u672c\u8a9e\u306e\u30d5\u30a1\u30a4\u30eb.txt", "\u0395\u03bb\u03bb\u03b7\u03bd\u03b9\u03ba\u03ac.txt",
    "\u0440\u0443\u0441\u0441\u043a\u0438\u0439.txt", "emoji-\U0001F600-face.txt", "tilde~1.txt", "dollar$sign.txt",
    "x" * 255, ("y" * 251) + ".txt", "\u3042" * 83 + ".txt", "A.B", "a", "1", "NAME.E", "lower.e", "MiXeD.eXt",
    "FOO~1.TXT", "foobar~1.txt", "ALLCAPS", "allcaps2", "Mixed.TXT", "mixed.TXT2",
]
seen = set()
for i, n in enumerate(names):
    d = "names/"
    if n.casefold() in seen:
        d = "names/case%02d/" % i
    seen.add(n.casefold())
    put(d + n, 10 + i)
put("emptydir/.keep-not", data=b"")
os.remove(os.path.join(a.dir, "emptydir/.keep-not"))

# a directory that spans many clusters
for i in range(a.many):
    put("many/file-number-%05d.txt" % i, data=("content %d\n" % i).encode())

# deep tree
if a.deep:
    p = "/".join("d%03d" % i for i in range(a.deep))
    put(p + "/bottom.txt", data=b"at the bottom\n")

# root files for the FAT12/16 fixed root
for i in range(a.root_files):
    put("rootfile-number-%04d.txt" % i, data=b"r%d\n" % i)
