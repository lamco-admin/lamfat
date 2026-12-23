#!/usr/bin/env python3
"""Prints the tree under a mounted FAT volume in the audit's line format (see
tests/audit/mod.rs): the oracle for what Linux's vfat driver shows."""
import fcntl, hashlib, os, struct, sys

FAT_IOCTL_GET_ATTRIBUTES = 0x80047210

def esc(s):
    return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "\\r")

def attrs(path, is_dir):
    flags = os.O_RDONLY | (os.O_DIRECTORY if is_dir else 0)
    fd = os.open(path, flags)
    try:
        buf = fcntl.ioctl(fd, FAT_IOCTL_GET_ATTRIBUTES, b"\0\0\0\0")
        return struct.unpack("I", buf)[0] & 0x27
    finally:
        os.close(fd)

def walk(root, prefix, out):
    try:
        entries = list(os.scandir(root))
    except OSError as e:
        out.append("E\t%s\t%s" % (esc(prefix), e))
        return
    for e in entries:
        name = e.name
        path = prefix + "/" + esc(name)
        full = os.path.join(root, name)
        try:
            if e.is_dir(follow_symlinks=False):
                out.append("d\t%s\t%02x" % (path, attrs(full, True)))
                walk(full, path, out)
            else:
                h = hashlib.sha256()
                n = 0
                with open(full, "rb") as f:
                    while True:
                        b = f.read(1 << 20)
                        if not b:
                            break
                        h.update(b)
                        n += len(b)
                size = os.stat(full).st_size
                out.append("f\t%s\t%d\t%s\t%02x%s" % (path, size, h.hexdigest(), attrs(full, False),
                           "" if n == size else "\tread=%d" % n))
        except OSError as err:
            out.append("E\t%s\t%s" % (path, err))

out = []
walk(sys.argv[1], "", out)
out.sort()
sys.stdout.write("\n".join(out) + ("\n" if out else ""))
