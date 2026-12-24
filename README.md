# lamfat

[![Crates.io](https://img.shields.io/crates/v/lamfat.svg)](https://crates.io/crates/lamfat)
[![Docs.rs](https://docs.rs/lamfat/badge.svg)](https://docs.rs/lamfat)
[![CI](https://github.com/lamco-admin/lamfat/actions/workflows/ci.yml/badge.svg)](https://github.com/lamco-admin/lamfat/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/lamco-admin/lamfat/blob/main/LICENSE-MIT)
[![Website](https://img.shields.io/badge/website-lamco.ai-blue.svg)](https://lamco.ai/open-source/lamboot-filesystems/lamfat/)

A `no_std` FAT12/16/32 filesystem library that reads and writes, for embedded and
UEFI-bootloader contexts that need to read a kernel, or change files, on a FAT
volume without a userspace filesystem stack. LamBoot uses its reader as the
fallback for an XBOOTLDR partition and for FAT on a logical volume. It doesn't
write through lamfat.

Maintained fork of [rafalh/rust-fatfs](https://github.com/rafalh/rust-fatfs).
See [`PROVENANCE.md`](https://github.com/lamco-admin/lamfat/blob/main/PROVENANCE.md)
for the exact upstream commit and the full list of changes from upstream.

- **Website:** [lamfat](https://lamco.ai/open-source/lamboot-filesystems/lamfat/), and [LamBoot](https://lamco.ai/products/lamboot/), the bootloader it is published for
- **Documentation:** [docs.rs/lamfat](https://docs.rs/lamfat) and the [LamBoot docs](https://lamco.ai/products/lamboot/docs/)
- **Repository:** [github.com/lamco-admin/lamfat](https://github.com/lamco-admin/lamfat)
- **Company:** [Lamco Development LLC](https://lamco.ai/)

lamfat stays until upstream tags a `fatfs` 0.4.0 release on crates.io; LamBoot then moves to it.

## What it does

Given any seekable byte source (`IoBase + Read + Write + Seek`) holding a FAT
volume:

- Mounts the volume and exposes the root directory.
- Reads and writes files; creates and removes files and directories.
- Handles FAT12, FAT16, and FAT32, short (8.3) and long file names (`lfn`).

It is a maintained fork of the `fatfs` engine ([rust-fatfs](https://github.com/rafalh/rust-fatfs)),
published under a distinct crate name so it can be a dependency of the LamBoot
bootloader family and packaged for Debian/Fedora. The fork fixes crashes, data
loss on failed writes, and volumes the engine used to refuse; the list is in
[`PROVENANCE.md`](PROVENANCE.md) and the [`CHANGELOG.md`](CHANGELOG.md).

## What it reads, refuses and doesn't check

The reader was compared with Linux's vfat driver on real volumes (see "Checked
against"), and what it does with a volume that isn't plain is this.

**Reads, and shows what Linux shows:**

- FAT12, FAT16 and FAT32 with 512, 2,048 and 4,096-byte sectors (1,024 is accepted
  but untested), 512-byte to 64 KiB clusters, one or two FATs, reserved areas of 2
  to 64 sectors, and the FAT32 type taken from the BPB layout, so small FAT32
  volumes mount.
- Short names, with the NT case flags, decoded as code page 437. Long names up to
  255 UTF-16 units, ending at the first 0x0000. A long name whose checksum or order
  is wrong falls back to the short name.
- Fragmented chains, files up to 4 GiB less one byte, directories of 65,532 entries
  and more, a FAT12/16 root directory of any size, and a FAT32 root that isn't
  cluster 2.
- A volume at an offset inside a disk, when you give it a slice that starts there.
  It doesn't parse partition tables.

**Refuses, with `Error::CorruptedFileSystem`:**

- exFAT (the lamexfat crate reads that), media byte 0, a sector size that isn't a
  power of two from 512 to 4,096, sectors per cluster that isn't a power of two,
  no reserved sectors, no FAT, and a FAT32 root cluster of 0, 1 or past the volume.
- A file whose chain ends before its size, links to a free or bad cluster, or has
  no first cluster while the size isn't 0. `read` returns the error where it used
  to return the bytes before the break, and `seek` and `write` refuse the same
  files. A truncated kernel can't pass as a whole one.
- A cluster number outside the volume, and a directory whose chain loops.
- Five things Linux accepts and lamfat refuses: a FAT32 version field that isn't 0,
  16-bit and 32-bit sector totals that disagree, a total larger than the device, a
  nonzero root entry count on FAT32, and an active FAT the volume doesn't have.
- In strict mode, a missing 0x55AA signature and a missing or damaged FSInfo
  sector. With `strict(false)` the FSInfo problem is a warning and the free
  cluster count is ignored, and a writer then never writes FSInfo back.

**Differs from Linux, and neither is wrong:**

- A FAT12/16 root entry count that isn't a multiple of 16 mounts in lenient mode.
- A name that holds `/`, or is empty, is listed, where Linux fails the whole
  directory. Don't use a listed name as a path piece without checking it.
- A lone UTF-16 surrogate in a long name shows as U+FFFD.
- A directory without `.` and `..` lists its children.
- A directory entry can name one of its own ancestors. Path-based calls can't loop
  on that, because the path ends, but **a recursive walker must bound its depth**.

**Not checked:**

- Volumes made by Windows (none were available), and the dirty and I/O-error bits
  against Linux, which doesn't show them. Time stamps aren't compared.
- OEM code pages other than 437. Supply an `OemCpConverter` for those.
- A volume whose cluster count is exactly on a type boundary (4,084 or 4,085,
  65,524 or 65,525), and a main boot sector that's damaged while the backup is
  good. Neither lamfat nor Linux reads the backup.

## Checked against

Every volume below was made by `mkfs.fat`, filled through Linux's vfat driver or
mtools, and read twice, by Linux's driver on a read-only loop mount and by lamfat.
Each row compares every entry's path, size, SHA-256 and attributes. The scripts are
in [`scripts/real-images`](scripts/real-images), and you run them by hand with
`sudo` before a release.

| Source | Version | Volumes | lamfat result | Reader |
|---|---|---|---|---|
| Debian 13 (the host) | dosfstools 4.2 (2021-01-31), mtools 4.0.48 | 47 images from three matrices, 45 formatted and 27,100 entries | All 45 equal to Linux. `mkfs.fat` refused the other two | 0.5.0 |
| The real-image test set | the 21 images in `tests/real_images.rs` | 21 | All equal to Linux, or refused where Linux errors | 0.5.0 |
| Fedora 45 | dosfstools 4.2-19.fc45 | 9 | 9 of 9 equal | audit |
| Fedora rawhide | 4.2-28.fc46 | 9 | 9 of 9 | audit |
| Debian 13 (container) | 4.2-1.2 | 9 | 9 of 9 | audit |
| Debian forky/sid | 4.2-1.2 | 9 | 9 of 9 | audit |
| Ubuntu devel | 4.2-1.2build1 | 9 | 9 of 9 | audit |
| openSUSE Tumbleweed | 4.2-4.14 | 9 | 9 of 9 | audit |
| Arch Linux | 4.2-5 | 9 | 9 of 9 | audit |
| Alpine edge | 4.2 | 9 | 9 of 9 | audit |
| Rocky 9.9 | 4.2-3.el9 | 9 | 9 of 9 | audit |
| Rocky 10.3 | 4.2-12.el10 | 9 | 9 of 9 | audit |

The "audit" rows are the numbers from the pre-release audit, which read them with
lamfat 0.4.3 plus the fixes since, before the changes listed for 0.5.0. They weren't
read again for 0.5.0, because the ten container images aren't kept. Those 90 volumes
cover FAT12 on 16 MiB with 512-byte and 2 KiB sectors, FAT16 on 64 MiB with the
default and 128 root entries, and FAT32 at 160 MiB, 260 MiB on 4 KiB sectors, and
100 MiB with `-s 8`, `-f 1` and `-R 64`. No distribution ships a dosfstools newer
than 4.2, so these are ten packagings of one version. The "0.5.0" rows were read
with this release's reader. The audit also read 58 BPB and flag edits of a 300 MiB
FAT32 volume, the usual subset on FAT16 and FAT12, and 60 directory and chain
edits, and those weren't repeated for 0.5.0 either.

## Crash safety

lamfat has no journal and no transaction, and the writer does not promise that a
power cut or a crash leaves the volume consistent. What it does:

- `remove` deletes the directory entry before it frees the cluster chain, a
  directory that grows is zeroed before the new cluster joins the chain, and
  `rename` writes the new entry before it deletes the old one. A cut in the
  middle of those leaves, at worst, unreachable clusters, an entry listed
  twice, or a half-written name, never a file with no name or an entry that
  names free clusters.
- A cut can still leave a volume that needs `fsck.vfat` (or Windows' check
  disk): The two FAT copies are written one after the other, an entry is
  written field by field, and the FSInfo free count is written only at unmount.
- The dirty bit is set before the first write and cleared at unmount, so an
  unclean stop shows as a dirty volume.

Don't use the writer where a cut must not need repair. Read-only use, as in
LamBoot's fallback readers, is unaffected.

## Installation

```sh
cargo add lamfat
```

or in `Cargo.toml`:

```toml
[dependencies]
lamfat = "0.5"
```

## Usage sketch

```rust
use lamfat::{FileSystem, FsOptions};

// `disk` is anything implementing lamfat's IoBase + Read + Write + Seek over the
// FAT volume's bytes — a block device, a partition, or (with the std feature) a
// file wrapped in a buffering stream.
fn list_root<D: lamfat::ReadWriteSeek>(disk: D) -> Result<(), lamfat::Error<D::Error>> {
    let fs = FileSystem::new(disk, FsOptions::new())?;
    for entry in fs.root_dir().iter() {
        let entry = entry?;
        let _name = entry.file_name();
    }
    Ok(())
}
```

Complete examples (`ls`, `cat`, `write`, `mkfatfs`) are in the
[`examples/`](https://github.com/lamco-admin/lamfat/tree/main/examples) directory.
`audit_fat` is the reader the real-image check runs, not a tutorial.

## Features

- `std`: `std::io` integration. On by default; turn default features off for `no_std`.
- `alloc`: long-filename and format paths that need allocation. On by default.
- `lfn`: long file name (VFAT) support. On by default.
- `unicode`: full Unicode case handling for file names. On by default.
- `log_level_error`, `log_level_warn`, `log_level_info`, `log_level_debug` and
  `log_level_trace`: compile-time log verbosity ceilings, each including the ones
  before it. `log_level_trace` is on by default.

`chrono` (timestamps) is available as an opt-in dependency but is **off by
default**, so the default dependency tree is just `bitflags` + `log`.

## no_std

Set `default-features = false` for `no_std` operation. `alloc` is required for
long file names and formatting; the core read path works without it.

## Contributing

Issues and pull requests are welcome at
[github.com/lamco-admin/lamfat](https://github.com/lamco-admin/lamfat). Changes
that aren't specific to this fork belong upstream at
[rafalh/rust-fatfs](https://github.com/rafalh/rust-fatfs).

## License

MIT. See [`LICENSE-MIT`](LICENSE-MIT). Original copyright held by Rafał Harabień
(2017); fork-level modifications copyright Lamco Development LLC (2026). See
[`NOTICE`](NOTICE) and [`PROVENANCE.md`](PROVENANCE.md).
