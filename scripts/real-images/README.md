# Real-image check

Builds FAT12, FAT16 and FAT32 volumes with `mkfs.fat`, fills them through
Linux's vfat driver or through mtools, reads them back with Linux's driver as
the oracle, and compares every entry (path, size, SHA-256, attributes) with what
lamfat reads. Run it by hand, with `sudo`, before a release. It isn't in CI: It
needs loop devices and root, which hosted runners don't give, and what changes
between releases is lamfat, not `mkfs.fat`.

## What it needs

* root through `sudo` (loop devices, `mount -t vfat`)
* `mkfs.fat` and `fsck.fat` from dosfstools (`/usr/sbin` is added to `PATH`)
* mtools (`mcopy`, `mattrib`, `mdir`), `losetup`, `filefrag`, `python3`
* podman as root, only for the per-distribution rows (`container_mkfs.sh`)
* a work directory with room for a few GB, on disk and not in RAM

Images are sparse, but the kernel fills write real data. Delete the work
directory afterward.

## Variables

* `LAMFAT_WORK`: the work directory (default `/var/tmp/lamfat-real-images`)
* `LAMFAT_AUDIT_BIN`: the `audit_fat` example (default: under `CARGO_TARGET_DIR`,
  or `target/` in the repository)
* `LAMFAT_REAL_IMAGES`: the directory `tests/real_images.rs` reads; `mkreal.sh`
  builds one

## Run it

From the repository root:

```sh
export LAMFAT_WORK=/var/tmp/lamfat-real-images
cargo build --release --example audit_fat
scripts/real-images/mktrees.sh
# Every row of a matrix: build, fill, compare with Linux. One result line per image.
scripts/real-images/batch.sh scripts/real-images/matrix_host.txt "$LAMFAT_WORK/results-host.txt"
python3 -I scripts/real-images/tally.py "$LAMFAT_WORK/results-host.txt"
```

`matrix_host2.txt` and `matrix_host3.txt` hold more rows. Each line of a matrix is
`NAME|SIZE|METHOD|TREE|mkfs.fat arguments`, where METHOD is `kernel` (loop mount
and `cp`) or `mtools`.

Hand-edited volumes (`craft.py` lists the edits) start from an image built by
`batch.sh`:

```sh
scripts/real-images/runcraft.sh BASE_IMAGE TAG NAME...
```

Another distribution's `mkfs.fat`: run `container_mkfs.sh` in that distribution's
container with `$LAMFAT_WORK/pm` mounted at `/w` (it installs dosfstools and
formats empty images named `TAG_*.img`), then `distro.sh TAG` fills and compares
them:

```sh
sudo podman run --rm -v "$LAMFAT_WORK/pm:/w" \
  -v "$PWD/scripts/real-images/container_mkfs.sh:/m.sh:ro" IMAGE sh /m.sh TAG
scripts/real-images/distro.sh TAG
```

To run the comparison as a test, collect the images you want into one directory
and run the real-image tests over it:

```sh
scripts/real-images/mkreal.sh "$LAMFAT_WORK/real" NAME...
LAMFAT_REAL_IMAGES="$LAMFAT_WORK/real" cargo test --release --test real_images
```

`mkreal.sh` links the images from `$LAMFAT_WORK/img` and copies Linux's listings
from `$LAMFAT_WORK/out`, so keep the `img` and `out` directories until the test
has run.

## Cleanup

Each script detaches only the loop device it attached and unmounts what it
mounted. After a run, `losetup -a` should show what it showed before, and
nothing should be mounted under the work directory.
