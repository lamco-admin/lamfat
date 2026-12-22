#!/bin/bash
# A long fuzzing campaign on one target.
#
#   fuzz/campaign.sh <target> <minutes> [workers]
#
# Runs libFuzzer in fork mode, so <workers> processes share one corpus, and keeps
# going past crashes, timeouts and out-of-memory aborts so a single run collects
# every distinct failure. Triage them afterwards with fuzz/triage-artifacts.sh.
set -eu
target=${1:?usage: campaign.sh <target> <minutes> [workers]}
minutes=${2:?usage: campaign.sh <target> <minutes> [workers]}
workers=${3:-4}

# libFuzzer's fork mode keeps its working folders under $TMPDIR. /tmp is a
# RAM-backed tmpfs that other sessions share, and a long run can fill it, so
# default to a folder on disk and keep any value the caller already set.
export TMPDIR="${TMPDIR:-/var/tmp/fuzz-tmp}"
mkdir -p "$TMPDIR"

cd "$(dirname "$0")/.."
./fuzz/seed-corpus.sh

# Fork-mode children write fuzz-N.log into the current directory.
mkdir -p fuzz/logs
cd fuzz/logs
cargo +nightly fuzz run "$target" --target x86_64-unknown-linux-gnu --fuzz-dir .. -- \
    -fork="$workers" -ignore_crashes=1 -ignore_timeouts=1 -ignore_ooms=1 \
    -max_total_time=$((minutes * 60)) -rss_limit_mb=2048 -timeout=10 \
    -use_value_profile=1 -max_len=1048576
