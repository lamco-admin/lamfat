#!/bin/bash
# mktrees.sh: builds the content trees batch.sh's matrix names (tiny, small, full,
# root16) and mini, under $LAMFAT_WORK/tree. Deterministic.
set -eu
D=${LAMFAT_WORK:-/var/tmp/lamfat-real-images}; H=$(dirname "$(readlink -f "$0")")
T=$D/tree; mkdir -p "$T"
gen() { name=$1; shift; [ -d "$T/$name" ] || python3 -I "$H/gen_tree.py" "$T/$name" "$@"; }
gen mini --max-file 8193 --many 20 --deep 3
gen tiny --max-file 65537 --many 100 --deep 10
gen small --max-file 1048577 --many 300 --deep 40
gen full --max-file 33554432 --many 5000 --deep 100
gen root16 --max-file 65537 --many 50 --deep 10 --root-files 120
