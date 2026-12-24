#!/bin/bash
# oracle.sh IMAGE OUT [OFFSET [SIZELIMIT]]: attach IMAGE read-only on a loop device
# named here, mount it read-only with Linux's vfat driver, print the tree to OUT,
# unmount and detach that one loop device. Needs sudo. Prints REFUSED to OUT when
# Linux won't mount it.
set -u
export PATH=$PATH:/usr/sbin:/sbin
IMG=$1 OUT=$2 OFF=${3:-0} LIM=${4:-0}
MNT=${LAMFAT_WORK:-/var/tmp/lamfat-real-images}/mnt.$$
HERE=$(dirname "$(readlink -f "$0")")
sudo mkdir -p "$MNT"
args=(-f --show --read-only -o "$OFF")
[ "$LIM" != 0 ] && args+=(--sizelimit "$LIM")
LOOP=$(sudo losetup "${args[@]}" "$IMG") || { echo "REFUSED losetup" > "$OUT"; exit 1; }
cleanup() { mountpoint -q "$MNT" && sudo umount "$MNT"; sudo losetup -d "$LOOP"; sudo rmdir "$MNT" 2>/dev/null; }
trap cleanup EXIT
if ! msg=$(sudo mount -t vfat -o ro,iocharset=utf8${MOUNT_OPTS:+,$MOUNT_OPTS} "$LOOP" "$MNT" 2>&1); then
  echo "REFUSED	$msg" > "$OUT"; exit 0
fi
sudo python3 -I "$HERE/ref.py" "$MNT" > "$OUT"
