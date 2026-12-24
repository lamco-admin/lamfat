# lamfat — Provenance

This crate is a maintained fork of the upstream `fatfs` crate, published under a
distinct name so it can be a crates.io dependency of the LamBoot bootloader
family and packaged for Debian/Fedora (debcargo). It began as a republish of the
upstream code and now carries its own fixes.

## Upstream

- **Project:** rust-fatfs
- **Repository:** https://github.com/rafalh/rust-fatfs
- **License:** MIT
- **Original author:** Rafał Harabień
- **Vendored commit:** `c4b88477b22ca7e5131fbd8891f62a5deaa88e6e` (the in-tree
  0.4.0 `no_std` git line)

The upstream copyright is preserved in `LICENSE-MIT` (Rafał Harabień, 2017) with
the Lamco line added beneath it for the republish-level changes.

## Why we republished

- The `no_std` `IoBase`/`Read`/`Write`/`Seek` trait surface that LamBoot needs
  exists only on the 0.4.0 **git** line; the published crates.io `fatfs` 0.3.6 is
  `std`/`core_io`-based and predates that surface.
- LamBoot's already-working read-only FAT backend is built on this engine;
  publishing it as a named crate lets the bootloader depend on a crates.io
  release rather than a git pin, and lets debcargo package it for Debian main.
- Distinct crate name (`lamfat` ≠ `fatfs`) so the two never collide on crates.io.

## Changes from upstream

Packaging and hygiene:

| Area | Change | Rationale |
|---|---|---|
| Crate name | `fatfs` to `lamfat` (package and `[lib] name`); self-references in docs, examples and tests updated | Distinct published name |
| Default features | `chrono` removed from `default` (still opt-in) | Keeps `chrono`'s tree out of Debian main; the default tree is `bitflags` and `log` |
| Build hygiene | `README.md`, `PROVENANCE.md`, `NOTICE`, `CHANGELOG.md`, dual-copyright `LICENSE-MIT`, CI, `deny.toml`, Lamco `rustfmt` and `clippy` config, `#![forbid(unsafe_code)]`, fuzz targets | Required by the Lamco crate standard |

Source-logic changes (each is a commit in this repository, and the
[`CHANGELOG.md`](CHANGELOG.md) describes it):

- Errors instead of panics: a cluster number below 2 or past the last cluster,
  `truncate` on the root, a write past a short chain, a multi-byte first
  character in a new name, arithmetic on a hostile boot sector (checked or done
  in 64 bits), FAT entry offsets in 64 bits, an FSInfo free count of 0 treated
  as a hint, and a directory scan whose cluster chain loops.
- A directory is capped at the format's 65,536 entries, and the limit is checked
  before a name is written; reading is bounded by the volume instead.
- An active FAT the volume doesn't have is refused.
- A FAT32 BPB layout with fewer than 65,525 clusters mounts as FAT32, as Linux,
  mtools and `fsck.vfat` read it, and so does one that fills in the 16-bit
  sector count.
- A subdirectory entry with first cluster 0 is no longer the root.
- `.` and `..` can't be created, removed or renamed.
- `rename` can't move a directory into itself, updates the moved directory's
  `..`, writes the destination before deleting the source (and reserves its
  room first), and changes the stored name on a case-only rename.
- Appending to a chain whose last cluster is marked free is refused.
- Write order in `remove`, directory growth and `rename` is chosen so a power cut
  loses less (see "Crash safety" in the README).
- A file whose chain can't hold its size is an error from `read`, `seek` and
  `write`, not a short read. Short names decode as code page 437, and the NT case
  flags lower the decoded characters. Paths resolve with a loop. A long name ends
  at its first 0x0000, a label of NULs and spaces is empty, and with `strict(false)`
  a missing FSInfo sector is a warning. `FatType` and `Extent` are
  `#[non_exhaustive]`.

Upstream pull requests whose ideas informed these changes, with the code written
here independently: rafalh/rust-fatfs 121 (update `..` when moving a directory,
merged upstream), 128 (validate the active FAT, a directory containing itself,
cluster ranges) and 129 (write the new entry before freeing the old one in
rename). Nothing has been sent upstream.

## Verification

The upstream test suite and the regression tests for each fix pass on the host
(the `fsck` tests need `dosfstools` / `fsck.vfat` on `PATH`). CI builds the library for a
bare-metal `no_std` target (`thumbv7em-none-eabihf`) to prove no `std` leaked in.

## Maintenance policy

- We maintain this fork. Fixes, packaging and dependency currency land here.
- Published to crates.io as `lamfat`, distinct in name from the upstream `fatfs`
  crate.
- We may pull selected upstream fixes from the rust-fatfs git line as they land,
  and fixes made here may be offered upstream; that is decided separately.
