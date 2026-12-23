#!/bin/bash
# distro.sh TAG...: fill and compare every premade /var/tmp/lamfat-audit/pm/TAG_*.img
D=/var/tmp/lamfat-audit; H=$(dirname "$(readlink -f "$0")")
for tag in "$@"; do
  for f in $D/pm/${tag}_*.img; do
    n=$(basename "$f" .img); tree=small; case $n in *f12*) tree=tiny;; esac
    PREMADE=$f "$H/mkimg.sh" "$n" 0 kernel $D/tree/$tree 2>&1 | tail -1
    "$H/run1.sh" "$n" 2>&1 | grep -a -v '^   fsck' | head -4 | cut -c1-200
    rm -f -- "$D/img/$n.img"
  done
done
