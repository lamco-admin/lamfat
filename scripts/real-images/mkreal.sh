#!/bin/bash
# mkreal.sh DIR NAME...: builds the LAMFAT_REAL_IMAGES directory: symlinks to the images, copies of Linux's
# listings, and manifest.tsv. A name of the form NAME@OFFSET@LENGTH names a partition inside a disk image.
D=${LAMFAT_WORK:-/var/tmp/lamfat-real-images}; R=$1; shift; mkdir -p "$R"; : > "$R/manifest.tsv"
for spec in "$@"; do
  IFS=@ read -r n off len <<< "$spec"
  [ -f $D/img/$n.img ] || { echo "missing $n"; continue; }
  ln -sf $D/img/$n.img "$R/$n.img"; cp $D/out/$n.linux "$R/$n.linux"
  if [ -n "${len:-}" ]; then printf '%s.img\t%s.linux\t%s\t%s\n' $n $n "$off" "$len"; else printf '%s.img\t%s.linux\n' $n $n; fi >> "$R/manifest.tsv"
done
