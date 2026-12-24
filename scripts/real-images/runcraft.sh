#!/bin/bash
# runcraft.sh BASEIMG TAG NAME...: craft each edit of BASEIMG into img/TAG_NAME.img, then oracle + lamfat
D=${LAMFAT_WORK:-/var/tmp/lamfat-real-images}; H=$(dirname "$(readlink -f "$0")"); BASE=$1; TAG=$2; shift 2
mkdir -p $D/craft
for n in "$@"; do
  python3 -I "$H/craft.py" "$BASE" $D/craft "$n" || continue
  [ -f $D/craft/$n.img ] || continue
  mv $D/craft/$n.img $D/img/${TAG}_$n.img
  fsck.fat -n $D/img/${TAG}_$n.img > $D/img/${TAG}_$n.fsck 2>&1; echo "exit=$?" >> $D/img/${TAG}_$n.fsck
  "$H/run1.sh" ${TAG}_$n 2>&1 | head -${LINES_PER:-4} | cut -c1-${W:-260}
  [ -n "${KEEP:-}" ] || rm -f -- $D/img/${TAG}_$n.img
done
