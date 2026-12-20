#!/bin/sh
# Seeds the fuzz corpora from the crate's FAT12/16/32 test images, and replays
# the inputs that once crashed a target. Safe to rerun.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
images="$here/../resources"

mkdir -p "$here/corpus/fuzz_read_walk" "$here/corpus/fuzz_write_operations"
for image in "$images"/fat12.img "$images"/fat16.img "$images"/fat32.img; do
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
