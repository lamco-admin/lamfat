#!/usr/bin/env python3
"""craft.py BASE.img OUTDIR NAME...: copies BASE (a FAT12/16/32 image made by
mkfs.fat and filled by the kernel or mtools) to OUTDIR/NAME.img and applies the
named edit. Edits are byte-level and use only layout facts measured from
images (see the dossier's wire-level section)."""
import subprocess, struct, sys, os

class Fat:
    def __init__(self, path):
        self.f = open(path, "r+b")
        b = self.rd(0, 512)
        self.bps, self.spc, self.rsvd, self.nfats = struct.unpack_from("<HBHB", b, 11)
        self.rootent, self.tot16 = struct.unpack_from("<HH", b, 17)
        self.spf16 = struct.unpack_from("<H", b, 22)[0]
        self.tot32 = struct.unpack_from("<I", b, 32)[0]
        self.spf32 = struct.unpack_from("<I", b, 36)[0]
        self.fat32 = self.spf16 == 0
        self.spf = self.spf32 if self.fat32 else self.spf16
        self.rootclus = struct.unpack_from("<I", b, 44)[0] if self.fat32 else 0
        self.rootsec = self.rsvd + self.nfats * self.spf
        rootsecs = (self.rootent * 32 + self.bps - 1) // self.bps
        self.data = self.rootsec + rootsecs
        tot = self.tot16 or self.tot32
        self.clusters = (tot - self.data) // self.spc
        self.cbytes = self.bps * self.spc
        self.is12 = (not self.fat32) and self.clusters < 4085
    def rd(self, off, n):
        self.f.seek(off); return self.f.read(n)
    def wr(self, off, b):
        self.f.seek(off); self.f.write(b)
    def patch(self, off, b): self.wr(off, bytes(b))
    def fatoff(self, i, n):
        base = (self.rsvd + i * self.spf) * self.bps
        if self.fat32: return base + n * 4
        if self.is12: return base + n * 3 // 2
        return base + n * 2
    def get(self, n, which=0):
        o = self.fatoff(which, n)
        if self.fat32: return struct.unpack("<I", self.rd(o, 4))[0] & 0x0FFFFFFF
        if self.is12:
            v = struct.unpack("<H", self.rd(o, 2))[0]
            return (v >> 4) if n & 1 else (v & 0xFFF)
        return struct.unpack("<H", self.rd(o, 2))[0]
    def put(self, n, v, only=None):
        for i in range(self.nfats) if only is None else [only]:
            o = self.fatoff(i, n)
            if self.fat32:
                old = struct.unpack("<I", self.rd(o, 4))[0]
                self.wr(o, struct.pack("<I", (old & 0xF0000000) | (v & 0x0FFFFFFF)))
            elif self.is12:
                old = struct.unpack("<H", self.rd(o, 2))[0]
                new = (old & 0x000F) | (v << 4) if n & 1 else (old & 0xF000) | (v & 0xFFF)
                self.wr(o, struct.pack("<H", new))
            else:
                self.wr(o, struct.pack("<H", v))
    def eoc(self): return 0x0FFFFFFF if self.fat32 else (0xFFF if self.is12 else 0xFFFF)
    def coff(self, c): return (self.data + (c - 2) * self.spc) * self.bps
    def chain(self, c):
        out = []
        while 2 <= c < self.clusters + 2 and len(out) < 100000:
            out.append(c); c = self.get(c)
            if c in out: break
        return out
    def free(self, n):
        out = []
        for c in range(2, self.clusters + 2):
            if self.get(c) == 0:
                out.append(c)
                if len(out) == n: return out
        raise SystemExit("no free clusters")
    def alloc(self, data, link=True):
        n = max(1, (len(data) + self.cbytes - 1) // self.cbytes)
        cl = self.free(n)
        for i, c in enumerate(cl):
            self.put(c, cl[i + 1] if i + 1 < n else self.eoc())
            self.wr(self.coff(c), (data[i * self.cbytes:(i + 1) * self.cbytes]).ljust(self.cbytes, b"\0"))
        return cl
    def dirslots(self):
        """(offset list of every 32-byte slot in the root directory)"""
        if not self.fat32:
            return [self.rootsec * self.bps + i * 32 for i in range(self.rootent)]
        out = []
        for c in self.chain(self.rootclus):
            out += [self.coff(c) + i * 32 for i in range(self.cbytes // 32)]
        return out
    def append_entries(self, entries):
        slots = self.dirslots()
        first = next(i for i, o in enumerate(slots) if self.rd(o, 1)[0] == 0)
        for k, e in enumerate(entries):
            assert len(e) == 32
            self.wr(slots[first + k], e)

def sfn(name, ext, attr=0x20, nt=0, cl=0, size=0):
    n = name.encode("latin-1").ljust(8, b" ")[:8] + ext.encode("latin-1").ljust(3, b" ")[:3]
    return n + struct.pack("<BBBHHHHHHHI", attr, nt, 0, 0x0000, 0x5A21, 0x5A21, cl >> 16, 0x0000, 0x5A21, cl & 0xFFFF, size)

def lfn_sum(short11):
    s = 0
    for b in short11:
        s = (((s & 1) << 7) + (s >> 1) + b) & 0xFF
    return s

def lfn_entries(name, short11, chk=None, end_marker=True, skip_seq=None, junk_after_term=False):
    u = name.encode("utf-16-le", "surrogatepass")
    units = [struct.unpack_from("<H", u, i)[0] for i in range(0, len(u), 2)]
    if len(units) % 13 or True:
        if len(units) % 13: units += [0] + [0xFFFF] * (12 - len(units) % 13) if not junk_after_term else [0] + [0x1234] * (12 - len(units) % 13)
    n = len(units) // 13
    chk = lfn_sum(short11) if chk is None else chk
    out = []
    for s in range(n, 0, -1):
        part = units[(s - 1) * 13:s * 13]
        seq = s | (0x40 if s == n and end_marker else 0)
        if skip_seq == s: continue
        e = struct.pack("<B10sBBB12sH4s", seq, b"".join(struct.pack("<H", x) for x in part[:5]), 0x0F, 0, chk,
                        b"".join(struct.pack("<H", x) for x in part[5:11]), 0,
                        b"".join(struct.pack("<H", x) for x in part[11:13]))
        out.append(e)
    return out

def entry_with_file(fat, name, ext, data, attr=0x20, nt=0, size=None, lfn=None, **kw):
    cl = fat.alloc(data)[0] if data is not None else 0
    short = sfn(name, ext, attr, nt, cl, len(data) if size is None else size)
    ents = (lfn_entries(lfn, short[:11], **kw) if lfn else []) + [short]
    return ents

def apply(fat, name):
    P = fat.patch; r = fat.rd
    big = bytes(range(256)) * 40
    z = "\0"
    if name == "base": return
    # ---- BPB
    if name == "sig28": P(0x42 if fat.fat32 else 0x26, [0x28])
    elif name == "sig00": P(0x42 if fat.fat32 else 0x26, [0x00])
    elif name == "jmp_e9": P(0, [0xE9, 0x00, 0x00])
    elif name == "jmp_zero": P(0, [0, 0, 0])
    elif name == "jmp_eb_nop": P(0, [0xEB, 0x58, 0x90])
    elif name == "no55aa": P(510, [0, 0])
    elif name == "bad55aa": P(510, [0xAA, 0x55])
    elif name == "media_f0": P(21, [0xF0])
    elif name == "media_00": P(21, [0x00])
    elif name == "media_fat0_differs": fat.put(0, 0xF0 if not fat.fat32 else 0x0FFFFFF0, only=0)
    elif name == "fsver_1": P(42, [1, 0])
    elif name == "fsver_ffff": P(42, [0xFF, 0xFF])
    elif name == "hidden_max": P(28, [0xFF] * 4)
    elif name == "tot16_to_32":
        t = fat.tot16 or fat.tot32
        P(19, [0, 0]); P(32, struct.pack("<I", t))
    elif name == "tot_conflict": P(19, struct.pack("<H", 100)); P(32, struct.pack("<I", 5000))
    elif name == "tot_zero": P(19, [0, 0]); P(32, [0] * 4)
    elif name == "tot_big": P(19, [0, 0]); P(32, [0xFF] * 4)
    elif name == "tot_smaller":
        t = (fat.tot16 or fat.tot32) // 2
        if fat.tot16: P(19, struct.pack("<H", t))
        else: P(32, struct.pack("<I", t))
    elif name == "bps_0": P(11, [0, 0])
    elif name == "bps_513": P(11, struct.pack("<H", 513))
    elif name == "bps_256": P(11, struct.pack("<H", 256))
    elif name == "bps_1024": P(11, struct.pack("<H", 1024))
    elif name == "spc_0": P(13, [0])
    elif name == "spc_3": P(13, [3])
    elif name == "spc_255": P(13, [255])
    elif name == "rsvd_0": P(14, [0, 0])
    elif name == "rsvd_big": P(14, [0xFF, 0xFF])
    elif name == "fats_0": P(16, [0])
    elif name == "fats_1": P(16, [1])
    elif name == "fats_3": P(16, [3])
    elif name == "fats_255": P(16, [255])
    elif name == "spf_0":
        if fat.fat32: P(36, [0] * 4)
        else: P(22, [0, 0])
    elif name == "spf_max":
        if fat.fat32: P(36, [0xFF] * 4)
        else: P(22, [0xFF, 0xFF])
    elif name == "rootent_0": P(17, [0, 0])
    elif name == "rootent_odd": P(17, struct.pack("<H", 513))
    elif name == "rootent_nonzero32": P(17, struct.pack("<H", 512))
    elif name == "extflags_a1_stale0":
        P(40, [0x81, 0]); [fat.put(c, 0, only=0) for c in range(3, 100)]
    elif name == "extflags_a0": P(40, [0x80, 0])
    elif name == "extflags_a1_ok": P(40, [0x81, 0])
    elif name == "extflags_a5": P(40, [0x85, 0])
    elif name == "rootclus_0": P(44, [0] * 4)
    elif name == "rootclus_1": P(44, [1, 0, 0, 0])
    elif name == "rootclus_far": P(44, [0xF0, 0xFF, 0xFF, 0x0F])
    elif name == "rootclus_ffff": P(44, [0xFF] * 4)
    elif name == "rootclus_moved":
        old = fat.chain(fat.rootclus); data = b"".join(r(fat.coff(c), fat.cbytes) for c in old)
        new = fat.alloc(data); P(44, struct.pack("<I", new[0]))
        for c in old: fat.put(c, 0)
        # the data of the new root sits where the first free clusters were
    elif name == "fsinfo_0": P(48, [0, 0])
    elif name == "fsinfo_badsig": fs = struct.unpack_from("<H", r(0, 512), 48)[0]; P(fs * fat.bps, [0, 0, 0, 0])
    elif name == "fsinfo_freemax": fs = struct.unpack_from("<H", r(0, 512), 48)[0]; P(fs * fat.bps + 488, [0xFF] * 8)
    elif name == "fsinfo_freezero": fs = struct.unpack_from("<H", r(0, 512), 48)[0]; P(fs * fat.bps + 488, [0] * 8)
    elif name == "bkboot_0": P(50, [0, 0])
    elif name == "bkboot_wrongsector":
        bk = struct.unpack_from("<H", r(0, 512), 50)[0]; P(bk * fat.bps, [0] * 512)
    elif name == "main_boot_corrupt_backup_ok":
        P(0, [0] * 11)
    elif name == "dirty_bit":
        P(0x41 if fat.fat32 else 0x25, [1]); fat.put(1, (0x07FFFFFF if fat.fat32 else (0x7FFF if not fat.is12 else 0xFFF)))
    elif name == "fat1_clean_cleared":
        fat.put(1, 0x07FFFFFF if fat.fat32 else 0x7FFF)
    elif name == "fat1_hard_error":
        fat.put(1, 0x0BFFFFFF if fat.fat32 else 0xBFFF)
    elif name == "fat1_both_cleared":
        fat.put(1, 0x03FFFFFF if fat.fat32 else 0x3FFF)
    elif name == "fat1_zero":
        fat.put(1, 0)
    elif name == "fat0_garbage":
        fat.put(0, 0)
    # ---- entries
    elif name == "lfn_ok":
        fat.append_entries(entry_with_file(fat, "LONGFI~1", "TXT", big, lfn="A Rather Long File Name.txt"))
    elif name == "lfn_badsum":
        fat.append_entries(entry_with_file(fat, "LONGFI~1", "TXT", big, lfn="A Rather Long File Name.txt", chk=0x55))
    elif name == "lfn_noend":
        fat.append_entries(entry_with_file(fat, "LONGFI~1", "TXT", big, lfn="A Rather Long File Name.txt", end_marker=False))
    elif name == "lfn_gap":
        fat.append_entries(entry_with_file(fat, "LONGFI~1", "TXT", big, lfn="x" * 30 + ".txt", skip_seq=2))
    elif name == "lfn_orphan_then_short":
        e = lfn_entries("Orphan Name Never Used.txt", b"NOTTHISNAME ")
        fat.append_entries(e + entry_with_file(fat, "REALNAME", "TXT", big))
    elif name == "lfn_orphan_then_deleted":
        e = lfn_entries("Orphan Name Never Used.txt", b"NOTTHISNAME ")
        d = bytearray(sfn("GONE", "TXT")); d[0] = 0xE5
        fat.append_entries(e + [bytes(d)] + entry_with_file(fat, "AFTER", "TXT", big))
    elif name == "lfn_20_badsum":
        fat.append_entries(entry_with_file(fat, "TWENTY~1", "TXT", big, lfn=("n" * 250) + ".txt", chk=0x11))
    elif name == "lfn_20_ok":
        fat.append_entries(entry_with_file(fat, "TWENTY~1", "TXT", big, lfn=("n" * 250) + ".txt"))
    elif name == "lfn_21_entries":
        e = lfn_entries(("n" * 265), b"TWENTY~1TXT")
        fat.append_entries(e + [sfn("TWENTY~1", "TXT", cl=fat.alloc(big)[0], size=len(big))])
    elif name == "lfn_lone_surrogate":
        fat.append_entries(entry_with_file(fat, "SURR~1", "TXT", big, lfn="a\ud800b.txt"))
    elif name == "lfn_pair":
        fat.append_entries(entry_with_file(fat, "EMOJI~1", "TXT", big, lfn="\U0001F600 pair.txt"))
    elif name == "chain_fragmented":
        n = 60
        cl = fat.free(n * 3)[::3][:n][::-1]
        data = bytes(i % 251 for i in range(n * fat.cbytes))
        for i, c in enumerate(cl):
            fat.put(c, cl[i + 1] if i + 1 < n else fat.eoc())
            fat.wr(fat.coff(c), data[i * fat.cbytes:(i + 1) * fat.cbytes])
        fat.append_entries([sfn("FRAGMENT", "BIN", cl=cl[0], size=len(data) - 77)])
    elif name == "lfn_zero_pad":
        short = sfn("ZEROPD~1", "TXT", cl=fat.alloc(big)[0], size=len(big))
        e = lfn_entries("pad.txt", short[:11], junk_after_term=True)
        e = [bytes(x).replace(b"\x34\x12", b"\x00\x00") for x in e]
        fat.append_entries(e + [short])
    elif name == "eoc_single":
        ents = []
        for i, v in enumerate([0xFF8, 0xFFA, 0xFFF] if fat.is12 else ([0xFFF8, 0xFFFA, 0xFFFF] if not fat.fat32 else [0x0FFFFFF8, 0x0FFFFFFA, 0x0FFFFFFF, 0x1FFFFFFF, 0xFFFFFFFF])):
            c = fat.alloc(b"x" * 100)[0]
            if fat.fat32:
                for w in range(fat.nfats): fat.wr(fat.fatoff(w, c), struct.pack("<I", v))
            else: fat.put(c, v)
            ents.append(sfn("EOC%d" % i, "BIN", cl=c, size=100))
        fat.append_entries(ents)
    elif name == "lfn_junk_after_term":
        fat.append_entries(entry_with_file(fat, "JUNK~1", "TXT", big, lfn="junk.txt", junk_after_term=True))
    elif name == "lfn_slash":
        fat.append_entries(entry_with_file(fat, "SLASH~1", "TXT", big, lfn="a/b.txt"))
    elif name == "lfn_dots":
        fat.append_entries(entry_with_file(fat, "DOTS~1", "TXT", big, lfn="..."))
    elif name == "lfn_empty_name":
        fat.append_entries(entry_with_file(fat, "EMPTY~1", "TXT", big, lfn="\0"))
    elif name == "e5_deleted":
        d = bytearray(sfn("DELETED", "TXT", cl=fat.alloc(big)[0], size=len(big))); d[0] = 0xE5
        fat.append_entries([bytes(d)] + entry_with_file(fat, "KEPT", "TXT", big))
    elif name == "e5_lead_byte":
        s = bytearray(sfn("XAME", "TXT", cl=fat.alloc(big)[0], size=len(big))); s[0] = 0x05
        fat.append_entries([bytes(s)])
    elif name == "dir_end_early":
        e = sfn("NOTSEEN", "TXT", cl=fat.alloc(big)[0], size=len(big))
        fat.append_entries([b"\0" * 32, e])
    elif name == "volume_label":
        fat.append_entries([sfn("MYLABEL", "", attr=0x08)])
    elif name == "volume_label_in_subdir":
        fat.append_entries([sfn("MYLABEL", "", attr=0x08), sfn("MYLABEL2", "", attr=0x08)])
    elif name in ("attr_hsr", "attr_reserved_bits", "attr_dir_with_data", "attr_lfn_bits_no_lfn"):
        a = {"attr_hsr": 0x27, "attr_reserved_bits": 0xE0 | 0x20, "attr_dir_with_data": 0x10, "attr_lfn_bits_no_lfn": 0x0F}[name]
        fat.append_entries([sfn("ATTRS", "BIN", attr=a, cl=fat.alloc(big)[0], size=len(big))])
    elif name == "nt_flags":
        fat.append_entries([sfn("LOWBASE", "TXT", nt=0x08, cl=fat.alloc(big)[0], size=len(big)),
                            sfn("LOWEXT", "TXT", nt=0x10, cl=fat.alloc(big)[0], size=len(big)),
                            sfn("LOWBOTH", "TXT", nt=0x18, cl=fat.alloc(big)[0], size=len(big)),
                            sfn("NOEXT", "", nt=0x18, cl=fat.alloc(big)[0], size=len(big)),
                            sfn("RESBITS", "TXT", nt=0xE7, cl=fat.alloc(big)[0], size=len(big))])
    elif name == "nt_flags_with_lfn":
        fat.append_entries(entry_with_file(fat, "MIXED", "TXT", big, nt=0x18, lfn="MiXeD.TxT"))
    elif name == "oem_high_byte":
        fat.append_entries([sfn("CAF\x82", "TXT", cl=fat.alloc(big)[0], size=len(big)), sfn("\x8e\x99\x9a", "BIN", cl=fat.alloc(big)[0], size=len(big))])
    elif name == "name_illegal_chars":
        fat.append_entries([sfn("A*B?", "TXT", cl=fat.alloc(big)[0], size=len(big)), sfn("   ", "TXT", cl=fat.alloc(big)[0], size=len(big)),
                            sfn("A\x01B", "TXT", cl=fat.alloc(big)[0], size=len(big)), sfn("A.B", "TXT", cl=fat.alloc(big)[0], size=len(big))])
    elif name == "size_zero_with_cluster":
        fat.append_entries([sfn("ZEROCL", "BIN", cl=fat.alloc(big)[0], size=0)])
    elif name == "size_pos_no_cluster":
        fat.append_entries([sfn("NOCLUS", "BIN", cl=0, size=1000)])
    elif name == "chain_shorter":
        fat.append_entries([sfn("SHORTCH", "BIN", cl=fat.alloc(bytes(fat.cbytes))[0], size=fat.cbytes * 5)])
    elif name == "chain_longer":
        cl = fat.alloc(bytes(range(256)) * (fat.cbytes * 4 // 256 + 1))[0]
        fat.append_entries([sfn("LONGCH", "BIN", cl=cl, size=fat.cbytes)])
    elif name == "chain_cycle":
        cl = fat.alloc(bytes(fat.cbytes * 3))
        fat.put(cl[-1], cl[0])
        fat.append_entries([sfn("CYCLE", "BIN", cl=cl[0], size=fat.cbytes * 8)])
    elif name == "chain_self":
        cl = fat.alloc(bytes(fat.cbytes))
        fat.put(cl[0], cl[0])
        fat.append_entries([sfn("SELF", "BIN", cl=cl[0], size=fat.cbytes * 2)])
    elif name == "chain_bad_cluster":
        cl = fat.alloc(bytes(range(256)) * (fat.cbytes * 3 // 256))
        fat.put(cl[1], 0x0FFFFFF7 if fat.fat32 else (0xFFF7 if not fat.is12 else 0xFF7))
        fat.append_entries([sfn("BADCL", "BIN", cl=cl[0], size=fat.cbytes * 3)])
    elif name == "chain_to_free":
        cl = fat.alloc(bytes(range(256)) * (fat.cbytes * 3 // 256))
        fat.put(cl[1], 0)
        fat.append_entries([sfn("TOFREE", "BIN", cl=cl[0], size=fat.cbytes * 3)])
    elif name == "chain_to_reserved":
        cl = fat.alloc(bytes(range(256)) * (fat.cbytes * 3 // 256))
        fat.put(cl[1], 1)
        fat.append_entries([sfn("TORSVD", "BIN", cl=cl[0], size=fat.cbytes * 3)])
    elif name == "chain_past_fat":
        cl = fat.alloc(bytes(range(256)) * (fat.cbytes * 3 // 256))
        fat.put(cl[1], fat.clusters + 2 + 5 if not fat.is12 else 0xFF0)
        fat.append_entries([sfn("PASTFAT", "BIN", cl=cl[0], size=fat.cbytes * 3)])
    elif name == "chain_first_past_fat":
        fat.append_entries([sfn("FIRSTPAS", "BIN", cl=fat.clusters + 10, size=100)])
    elif name == "chain_first_reserved":
        fat.append_entries([sfn("FIRST1", "BIN", cl=1, size=100)])
    elif name == "chain_eoc_variants":
        ents = []
        for i, v in enumerate([0xFF8, 0xFFA, 0xFFF] if fat.is12 else ([0xFFF8, 0xFFFA, 0xFFFF] if not fat.fat32 else [0x0FFFFFF8, 0x0FFFFFFA, 0x0FFFFFFF])):
            c = fat.alloc(big)[0]; fat.put(c, v)
            ents.append(sfn("EOC%d" % i, "BIN", cl=c, size=len(big)))
        fat.append_entries(ents)
    elif name == "chain_eoc_hibits" and fat.fat32:
        c = fat.alloc(big)[0]; fat.wr(fat.fatoff(0, c), struct.pack("<I", 0xFFFFFFFF)); fat.wr(fat.fatoff(1, c), struct.pack("<I", 0xFFFFFFFF))
        fat.append_entries([sfn("HIBITS", "BIN", cl=c, size=len(big))])
    elif name == "chain_mid_hibits" and fat.fat32:
        c = fat.alloc(bytes(range(256)) * (fat.cbytes * 2 // 256))
        for x in (0, 1): fat.wr(fat.fatoff(x, c[0]), struct.pack("<I", 0xF0000000 | c[1]))
        fat.append_entries([sfn("MIDHI", "BIN", cl=c[0], size=fat.cbytes * 2)])
    elif name == "size_4g_short_chain":
        fat.append_entries([sfn("HUGE", "BIN", cl=fat.alloc(big)[0], size=0xFFFFFFFF)])
    elif name == "dir_cycle":
        sub = bytearray(fat.cbytes)
        c = fat.alloc(bytes(fat.cbytes))[0]
        sub[0:32] = sfn(".", "", 0x10, cl=c); sub[32:64] = sfn("..", "", 0x10, cl=0)
        sub[64:96] = sfn("INNER", "", 0x10, cl=c)
        fat.wr(fat.coff(c), bytes(sub))
        fat.append_entries([sfn("LOOPDIR", "", 0x10, cl=c)])
    elif name == "dir_chain_cycle":
        cl = fat.alloc(bytes(fat.cbytes * 2))
        fat.put(cl[-1], cl[0])
        sub = bytearray(fat.cbytes * 2)
        sub[0:32] = sfn(".", "", 0x10, cl=cl[0]); sub[32:64] = sfn("..", "", 0x10, cl=0)
        for i in range(3, fat.cbytes * 2 // 32):
            sub[i * 32:i * 32 + 32] = sfn("F%05d" % i, "TXT", cl=0, size=0)
        fat.wr(fat.coff(cl[0]), bytes(sub[:fat.cbytes])); fat.wr(fat.coff(cl[1]), bytes(sub[fat.cbytes:]))
        fat.append_entries([sfn("CYCDIR", "", 0x10, cl=cl[0])])
    elif name == "dir_to_root":
        fat.append_entries([sfn("TOROOT", "", 0x10, cl=fat.rootclus if fat.fat32 else 0)])
    elif name == "dir_cluster_0":
        fat.append_entries([sfn("ZERODIR", "", 0x10, cl=0)])
    elif name == "dir_past_end":
        fat.append_entries([sfn("PASTDIR", "", 0x10, cl=fat.clusters + 50)])
    elif name == "dir_no_dots":
        c = fat.alloc(bytes(fat.cbytes))[0]
        fat.wr(fat.coff(c), sfn("INSIDE", "TXT", cl=fat.alloc(big)[0], size=len(big)))
        fat.append_entries([sfn("NODOTS", "", 0x10, cl=c)])
    elif name == "dir_size_nonzero":
        c = fat.alloc(bytes(fat.cbytes))[0]
        sub = bytearray(fat.cbytes); sub[0:32] = sfn(".", "", 0x10, cl=c); sub[32:64] = sfn("..", "", 0x10, cl=0)
        sub[64:96] = sfn("INSIDE", "TXT", cl=fat.alloc(big)[0], size=len(big)); fat.wr(fat.coff(c), bytes(sub))
        fat.append_entries([sfn("SIZED", "", 0x10, cl=c, size=12345)])
    elif name == "file_as_dir_flag":
        fat.append_entries([sfn("FAKEDIR", "TXT", 0x10, cl=fat.alloc(big)[0], size=len(big))])
    elif name == "dup_names":
        fat.append_entries(entry_with_file(fat, "SAME", "TXT", big) + entry_with_file(fat, "SAME", "TXT", big[:100]))
    elif name == "two_files_share_chain":
        c = fat.alloc(big)[0]
        fat.append_entries([sfn("SHAREA", "BIN", cl=c, size=len(big)), sfn("SHAREB", "BIN", cl=c, size=len(big))])
    elif name == "root_full_fat16" and not fat.fat32:
        slots = fat.dirslots()
        n = sum(1 for o in slots if r(o, 1)[0] != 0)
        fat.append_entries([sfn("FILL%03d" % i, "TXT", cl=0, size=0) for i in range(len(slots) - n)])
    else:
        raise SystemExit("unknown or inapplicable edit %s" % name)

if __name__ == "__main__":
    base, outdir, names = sys.argv[1], sys.argv[2], sys.argv[3:]
    for n in names:
        out = os.path.join(outdir, n + ".img")
        subprocess.run(["cp", "--sparse=always", base, out], check=True)
        try:
            apply(Fat(out), n)
        except SystemExit as e:
            os.remove(out); print("skip", n, e)
