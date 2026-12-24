# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.0] - 2026-12-23

This release is a 0.5.0, not a 0.4.4. `FatType` and `Extent` become
`#[non_exhaustive]`, which breaks a `match` on `FatType` without a wildcard arm
and any struct expression that builds an `Extent`, and `File::read` now returns
`Error::CorruptedFileSystem` where it returned a short count. Below 1.0 a
breaking change takes the minor number. `cargo semver-checks` against 0.4.3 reports
only the two `non_exhaustive` lints for the API. The behavior changes below need no
code change from callers that already handle `Error`.

### Breaking

- `FatType` and `Extent` are `#[non_exhaustive]`, as `Error`, `Date`, `Time` and
  `DateTime` already were. Add a `_` arm to a `match` on `FatType`. An `Extent` can
  only come from `File::extents`, and the two public fields still read the same.
  `SeekFrom` mirrors `std::io::SeekFrom` and stays exhaustive.
- `File::read` returns `Error::CorruptedFileSystem` when a file's cluster chain
  can't hold its size: The chain ends early, links to a free cluster or a bad one
  (0xFF7, 0xFFF7, 0x0FFFFFF7), or the file has a size and no first cluster. It
  returned the bytes before the break and `Ok`, so a truncated file read as a
  shorter, whole one. Linux answers EIO. `seek` to a position the chain can't
  reach and `write` over such a break return the same error. Directories have no
  size and still end at the end of their chain.

### Fixed

- Short names with bytes above 0x7F decode through code page 437, the page Linux
  defaults to, in `LossyOemCpConverter`. They showed U+FFFD, so two names could
  look the same and a lookup by the real name failed (mtools writes `CAF\x82.TXT`
  for `café.txt`). The NT case flags now lower the decoded characters, not the
  bytes, so a name mtools stores as 0x90 with the flag shows as `é`. Encoding stays
  ASCII only, and other code pages stay on the `OemCpConverter` hook.
- A path of a few hundred components overflowed the 128 KiB stack UEFI firmware
  commonly gives an application, and a stack overflow aborts the process. `open_dir`,
  `open_file`, `create_file`, `create_dir`, `remove` and `rename` walk the path
  with a loop, so stack use no longer grows with the component count.
- A long name ends at its first 0x0000. The units after the terminator are padding
  and aren't always 0xFFFF; they were taken as part of the name.
- A volume label of only NUL or space bytes is empty. Atari's `mkfs.fat -A` writes
  eleven NULs, which read back as a label of eleven NUL characters.
- With `strict(false)`, a FAT32 volume with a missing FSInfo sector (sector 0 or
  0xFFFF, or one past the reserved area) or a damaged one mounts with a warning and
  the free count unknown. Linux does the same. Strict mode refuses these volumes as
  before, and a writer never writes FSInfo back on a volume that had none, since the
  BPB's sector number may be 0, the boot sector.
- `File::extents` ends with an `Err(Error::CorruptedFileSystem)` item when the
  cluster chain ends, links to a free or bad cluster, before the file's size. It
  ended the list there with no error, so a caller mapping a file's clusters got a
  short map. A file that ends exactly at its chain's end and a zero-size file
  still yield no error.

- A file whose name starts with a multi-byte character (`é.txt`, `日本語.txt`)
  or is empty aborted `create_file`: Short-name generation sliced the name at
  byte index 1. It now skips the first character by its length.
- A directory entry or FAT link naming a cluster below 2 (or past the last
  cluster) underflowed the cluster-to-offset calculation. `offset_from_cluster`
  now checks the range and reports `Error::CorruptedFileSystem`.
- Every production `unwrap` and `panic!` is gone. `File::truncate` on the root
  directory returns `Error::InvalidInput` instead of panicking; writing into a
  cluster chain that has no cluster, and freeing a reserved cluster number,
  return `Error::CorruptedFileSystem`; the `chrono` conversions clamp a date the
  disk can't represent instead of aborting.

- A directory can't grow past the 65,536 entries a FAT directory may hold, and
  the limit is checked before the first byte of a new name is written. The
  earlier cap on directory reads cut the write off partway, leaving long-name
  entries with no short entry, and then made the directory unlistable. A create
  that doesn't fit now returns `Error::NotEnoughSpace` and changes nothing.
  Reading a directory is bounded by the size of the volume instead (and by
  loop detection, below), so a directory another tool made larger than the
  limit can be listed.
- A directory whose cluster chain loops is detected from the chain (Brent's
  cycle detection over the clusters a scan visits) and returns
  `Error::CorruptedFileSystem` after a few steps. The volume-size bound alone
  let a boot sector that claims a huge volume turn a one-cluster loop into half
  a minute of reading; the fuzzer found it.

- A boot sector that turns mirroring off and names an active FAT the volume
  doesn't have (the field is 4 bits, so up to 15) is refused with
  `Error::CorruptedFileSystem`. It used to place every FAT write past the FAT
  area, inside the data area, where it overwrote files; with a large FAT size
  the offset also overflowed.

- A FAT32 volume with fewer than 65,525 clusters mounts. The type is the BPB
  layout when that says FAT32 (`sectors_per_fat_16` is 0) and the cluster count
  otherwise, which is how Linux, mtools and `fsck.vfat` read what `mkfs.vfat -F 32`
  writes on a small partition or with big clusters. The reverse, a FAT12/16
  layout with a FAT32 cluster count, is still refused. A FAT32 volume that fills
  in the 16-bit sector count (`mkfs.vfat` does under 32 MiB) mounts too, as long
  as it agrees with the 32-bit one.

- A subdirectory entry whose first cluster is 0 is no longer taken for the root
  directory. Only `..` names the root that way. Opening such an entry gives a
  directory whose every read and write fails with `Error::CorruptedFileSystem`;
  before, `remove("evil/precious.conf")` removed a file from the root.

- `.` and `..` can't be created, removed or renamed from a path: `create_file("..")`,
  `create_dir(".")`, `remove("sub/.")` and `rename` with either name return
  `Error::InvalidInput`. Creating one stored an entry named `~1`, and removing
  `sub/.` freed `sub`'s cluster while its parent still listed it. Walking a path
  through `.` and `..` is unchanged.

- Appending to a file whose last cluster the FAT marks free returns
  `Error::CorruptedFileSystem`. The allocator found that same cluster, linked it
  to itself and returned `Ok`, so every byte of the file read as the appended
  data.

- `rename` refuses to move a directory into itself or into anything below it,
  returning `Error::InvalidInput` before changing the volume. It returned `Ok`
  and left no entry that names the directory, so `fsck.vfat` reclaimed the
  whole subtree.

- Moving a directory to another parent rewrites its `..` entry to name the new
  parent (0 for the root). It kept the old one, which `fsck.vfat` reports as
  "Invalid '..' entry" and which sent a walk up from the directory to the wrong
  place.

- A rename that can't finish leaves the file where it was. The destination
  entry is written before the source entry is deleted, and the room for it (the
  rest of a FAT12/16 root directory, or the clusters a growing directory needs)
  is checked and reserved first, so a destination that doesn't fit returns
  `Error::NotEnoughSpace` with nothing changed. It deleted the source first and
  lost the file when the write then failed. A rename into a directory with no
  room for the new name's entries now fails where one that only fit by reusing
  the old name's slots used to succeed. Creating a file in a full root
  directory or on a full volume no longer leaves long-name entries with no
  short entry.

- Renaming a file to the same name in another case (`entry.conf` to
  `ENTRY.CONF`) changes the stored name. It returned `Ok` and did nothing. The
  new entry gets a short name that no entry in the directory uses, the old one
  included, and needs the `lfn` feature; without it the call is still a no-op.

- Write order now keeps a power cut from doing damage that a later write can't
  undo. `remove` deletes the directory entry before it frees the cluster chain,
  so a cut leaves unreachable clusters (which `fsck.vfat` reclaims) and not an
  entry that names free ones. A directory that grows is zeroed before the new
  cluster joins the chain, so a cut can't make the cluster's old bytes read as
  entries. `rename` writes the new entry before the old one comes out, so a cut
  leaves the file with one name or both. This is no journal: A cut can still
  leave the volume needing `fsck.vfat`, and the README says what is and isn't
  covered.

### Changed

- The README says what the reader reads, refuses and doesn't check, with a
  "Checked against" table of the real-image results, and says a recursive walker
  must bound its depth because an entry can name an ancestor. It drops the
  `partition` example (there isn't one), lists all five `log_level_*` features, and
  says `std` is on by default. It no longer implies LamBoot writes through lamfat:
  LamBoot uses the reader as a fallback.
- `README.md`, `PROVENANCE.md`, `NOTICE` and the package description call lamfat
  a maintained fork of rust-fatfs and list the changes made to the source. The
  README states what the writer does and doesn't guarantee after a power cut.
- The crate's `homepage` is the lamfat page on lamco.ai, not the LamBoot product
  page.
- `examples/audit_fat.rs`, the tool `scripts/real-images` uses, stays in the
  repository and no longer ships in the published package. The `cat`, `ls`,
  `mkfatfs` and `write` examples still do.

### Added

- `scripts/real-images`, the by-hand check that builds volumes with `mkfs.fat`,
  fills them through the kernel or mtools, and compares lamfat with Linux's vfat
  driver entry by entry. It needs root, mtools and dosfstools, and isn't a CI job.
  The `audit_fat` example, the `real_images`, `audit_gaps`, `audit_hostile` and
  `audit_stack` tests, and `tests/non_exhaustive_enums.rs` go with it. No fixture
  images are added.
- `#![forbid(unsafe_code)]`, fuzz targets for the read path and for create,
  write, truncate, rename and remove, and CI that runs them weekly and denies
  `unwrap`, `expect`, `panic!`, `todo!` and `unreachable!` in library code.

## [0.4.3] - 2026-10-15

### Fixed

- Five `assert!`/`debug_assert!` equality checks are written as `assert_eq!`
  and `debug_assert_eq!`, which Rust 1.99's clippy (`manual_assert_eq`)
  requires; CI failed on them. Behavior is unchanged.

### Changed

- The description names Lamco Development LLC, the README gains website,
  documentation, install and contributing sections, and CI also runs weekly.

## [0.4.2] — 2026-06-08

### Changed

- Drop the `fscommon` dev-dependency from the tests and examples so the crate's
  test build needs no out-of-tree helper, easing Debian/Fedora packaging
  (`fscommon` is not in those archives). `BufStream` was only a buffering
  convenience; `FileSystem::new` accepts any `Read + Write + Seek` via
  `IntoStorage`, so tests and examples now pass the `File`/`Cursor` directly. The
  `partition` example (the sole `fscommon::StreamSlice` user) was removed;
  partition handling remains documented on `FileSystem::new`.
- Bump the `env_logger` dev-dependency to 0.11, which carries the archive's
  current version and raises the crate MSRV to 1.71 (`env_logger 0.11`'s floor).

## [0.4.0] — 2026-06-05

### Added

- Initial release: a faithful republish of `fatfs`
  (`rafalh/rust-fatfs` @ `c4b88477`, the `no_std` 0.4.0 git line) under the
  `lamfat` name, so it can be a published crates.io dependency of the LamBoot
  bootloader family and packaged for Debian/Fedora. `no_std` FAT12/16/32, read
  and write, short and long file names.

### Changed

- `chrono` removed from the default feature set (still available as an opt-in
  feature) so the default dependency tree is just `bitflags` + `log`.

See [`PROVENANCE.md`](PROVENANCE.md) for the exact upstream commit and the full
list of changes from upstream.

[Unreleased]: https://github.com/lamco-admin/lamfat/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/lamco-admin/lamfat/compare/v0.4.3...v0.5.0
[0.4.3]: https://github.com/lamco-admin/lamfat/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/lamco-admin/lamfat/compare/v0.4.0...v0.4.2
[0.4.0]: https://github.com/lamco-admin/lamfat/releases/tag/v0.4.0
