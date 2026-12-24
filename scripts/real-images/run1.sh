#!/bin/bash
# run1.sh NAME [OFFSET [LENGTH]]: oracle + lamfat + compare for img/NAME.img
set -u
D=${LAMFAT_WORK:-/var/tmp/lamfat-real-images}; H=$(dirname "$(readlink -f "$0")"); I=$D/img/$1.img; O=${2:-0}; L=${3:-0}
mkdir -p $D/out
"$H/oracle.sh" "$I" $D/out/$1.linux "$O" "$L"
args=("$I" "$O"); [ "$L" != 0 ] && args+=("$L")
LAM=${LAMFAT_AUDIT_BIN:-${CARGO_TARGET_DIR:-$H/../../target}/release/examples/audit_fat}
timeout 120 "$LAM" "${args[@]}" > $D/out/$1.lamfat 2>$D/out/$1.lamfat.err
echo "lamfat_exit=$?" >> $D/out/$1.lamfat.err
printf '%s: ' "$1"; python3 -I "$H/cmp.py" $D/out/$1.linux $D/out/$1.lamfat; echo "   fsck: $(tail -3 $D/img/$1.fsck 2>/dev/null | tr '\n' ' ' | cut -c1-120)"
