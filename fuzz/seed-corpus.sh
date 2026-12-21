#!/bin/sh
# Seeds the fuzz corpora with images that fit the campaign's 1 MiB input limit,
# and replays the inputs that once crashed a target. Safe to rerun.
#
# The crate's own FAT16 and FAT32 test images are 2.5 MB and 34 MB. libFuzzer cuts
# an input at the limit, which leaves a boot sector describing a volume that
# isn't there, so those two are skipped. With mkfs.vfat and mtools installed, small
# FAT12 and FAT32 volumes holding nested directories and long names stand in.
set -eu
PATH=$PATH:/sbin:/usr/sbin
seeds=
here=$(cd "$(dirname "$0")" && pwd)
images="$here/../resources"

mkdir -p "$here/corpus/fuzz_read_walk" "$here/corpus/fuzz_write_operations"
limit=1048576

if command -v mkfs.vfat >/dev/null 2>&1 && command -v mcopy >/dev/null 2>&1; then
    made=$(mktemp -d)
    echo seed > "$made/seed.txt"
    for kind in 12 32; do
        image="$made/small$kind.img"
        truncate -s 1000K "$image"
        mkfs.vfat -F "$kind" -s 1 "$image" >/dev/null 2>&1 || continue
        mmd -i "$image" ::boot ::boot/loader ::deep
        mcopy -i "$image" "$made/seed.txt" ::boot/loader/entry-with-a-long-name.conf
        mcopy -i "$image" "$made/seed.txt" ::UPPER.TXT
        mcopy -i "$image" "$made/seed.txt" ::deep/x.bin
        mcopy -i "$image" "$made/seed.txt" "::é.txt"
        seeds="$seeds $image"
    done
fi

for image in "$images"/fat12.img "$images"/fat16.img "$images"/fat32.img $seeds; do
    [ "$(wc -c < "$image")" -le "$limit" ] || continue
    name=$(basename "$image")
    cp -n "$image" "$here/corpus/fuzz_read_walk/$name" || true
    # Operations header: create a file, write to it, make a directory, rename, remove.
    { printf '\000\040\020\100\040\200\060\010\052\020\100\020\000\000\000\000'; head -c 16 /dev/zero; cat "$image"; } \
        > "$here/corpus/fuzz_write_operations/$name.ops"
done

for dir in "$here"/regression/*/; do
    [ -d "$dir" ] || continue
    target=$(basename "$dir")
    mkdir -p "$here/corpus/$target"
    cp -n "$dir"* "$here/corpus/$target/" || true
done

[ -z "${made:-}" ] || rm -rf "$made"
