#!/bin/bash
# Replays every saved failing input and groups them by where they fail, so a
# campaign that found one bug a thousand times reads as one line.
#
#   fuzz/triage-artifacts.sh [target...]     (all targets with artifacts by default)
set -u
cd "$(dirname "$0")"
bin=target/x86_64-unknown-linux-gnu/release
targets=("$@")
[ ${#targets[@]} -eq 0 ] && targets=($(ls artifacts 2>/dev/null))

for target in "${targets[@]}"; do
    [ -d "artifacts/$target" ] || continue
    echo "== $target"
    for input in artifacts/"$target"/*; do
        [ -f "$input" ] || continue
        out=$(timeout 30 "$bin/$target" -rss_limit_mb=2048 -timeout=10 "$input" 2>&1)
        site=$(printf '%s\n' "$out" | rg -m1 -o 'panicked at [^ ]+\.rs:[0-9]+' || true)
        if [ -z "$site" ]; then
            kind=$(printf '%s\n' "$out" | rg -m1 -o 'out-of-memory|timeout' || echo 'no failure on replay')
            frame=$(printf '%s\n' "$out" | rg -m1 -o '/crates/[a-z-]+/src/[a-z0-9_]+\.rs:[0-9]+' || true)
            site="$kind $frame"
        fi
        printf '%s\t%s\n' "$site" "$input"
    done | sort | awk -F'\t' '{count[$1]++; example[$1]=$2} END {for (s in count) printf "%5d  %s\n         e.g. %s\n", count[s], s, example[s]}'
done
