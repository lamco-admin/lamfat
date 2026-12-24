#!/bin/bash
# batch.sh MATRIX RESULTS [POSTFILE]: every line is NAME|SIZE|METHOD|TREE|mkfs args
D=${LAMFAT_WORK:-/var/tmp/lamfat-real-images}; H=$(dirname "$(readlink -f "$0")")
while IFS='|' read -r name size method tree args; do
  [ -z "$name" ] && continue
  POST=$H/post_unicode.sh
  [ "$tree" = full ] || POST=
  # shellcheck disable=SC2086
  POST=$POST "$H/mkimg.sh" "$name" "$size" "$method" "$D/tree/$tree" $args 2>&1 | tail -2
  [ -f $D/img/$name.fsck ] && "$H/run1.sh" "$name" 2>&1 | head -14
done < "$1" | tee -a "$2"
