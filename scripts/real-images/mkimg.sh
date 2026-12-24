#!/bin/bash
# mkimg.sh NAME SIZE METHOD TREEDIR [mkfs args...]
# Makes $LAMFAT_WORK/img/NAME.img, formats it with mkfs.fat, fills it from
# TREEDIR by METHOD (kernel = loop mount read-write and cp; mtools = mcopy), sets
# attributes on a few names with mattrib, and records fsck.fat -n in NAME.fsck.
set -eu
export PATH=$PATH:/usr/sbin:/sbin
NAME=$1 MB=$2 METHOD=$3 TREE=$4; shift 4
D=${LAMFAT_WORK:-/var/tmp/lamfat-real-images}; IMG=$D/img/$NAME.img; mkdir -p $D/img
if [ -z "${PREMADE:-}" ]; then rm -f "$IMG"; truncate -s ${MB} "$IMG"; fi
if [ -n "${PREMADE:-}" ]; then cp --sparse=always "$PREMADE" "$IMG"; elif ! mkfs.fat "$@" "$IMG" > $D/img/$NAME.mkfs 2>&1; then echo "$NAME: mkfs.fat failed: $(tail -1 $D/img/$NAME.mkfs)"; exit 0; fi
if [ "$METHOD" = kernel ]; then
  MNT=$D/mnt.$$; sudo mkdir -p $MNT
  LOOP=$(sudo losetup -f --show "$IMG")
  trap 'mountpoint -q $MNT && sudo umount $MNT; sudo losetup -d $LOOP; sudo rmdir $MNT 2>/dev/null' EXIT
  sudo mount -t vfat -o iocharset=utf8 "$LOOP" $MNT
  sudo cp -r --no-preserve=all "$TREE"/. $MNT/
  [ -n "${POST:-}" ] && sudo env MNT=$MNT bash "$POST"
  sudo sync; sudo umount $MNT; sudo losetup -d $LOOP; sudo rmdir $MNT; trap - EXIT
else
  export MTOOLS_SKIP_CHECK=1
  (cd "$TREE" && mcopy -i "$IMG" -s -Q -m * ::/ 2>>$D/img/$NAME.mcopy.err || true)
  (cd "$TREE" && ls -A | grep '^\.' | while read -r f; do mcopy -i "$IMG" -s -Q -m "$f" ::/ 2>>$D/img/$NAME.mcopy.err || true; done)
fi
if mdir -i "$IMG" ::names >/dev/null 2>&1; then
  mattrib -i "$IMG" +h ::names/ABC.txt 2>/dev/null || true
  mattrib -i "$IMG" +s ::names/README.TXT 2>/dev/null || true
  mattrib -i "$IMG" +r ::names/a.b.c.d.e 2>/dev/null || true
  mattrib -i "$IMG" +h +s +r ::names/A.B 2>/dev/null || true
fi
fsck.fat -n "$IMG" > $D/img/$NAME.fsck 2>&1; echo "exit=$?" >> $D/img/$NAME.fsck
