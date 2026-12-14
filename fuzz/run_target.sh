#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Usage: run_target.sh TARGET SECONDS [extra libFuzzer arguments...]
#
# Fuzzes one target with the settings CI uses: the writable corpus in corpus/TARGET, the
# committed seeds in seeds/TARGET as a second (read-only) corpus directory, and a per-target
# input size limit. Run from any directory; needs cargo-fuzz and a nightly toolchain.
set -euo pipefail
cd "$(dirname "$0")"
target=$1
seconds=$2
shift 2
case "$target" in
  decode | diff_ref) max_len=65536 ;;
  roundtrip | ir_mutate) max_len=16384 ;;
  gen_stream | ir_build) max_len=4096 ;;
  seed_diff) max_len=2050 ;; # 2 configuration bytes plus 2 KiB of input
  *)
    echo "run_target.sh: unknown target $target" >&2
    exit 2
    ;;
esac
mkdir -p "corpus/$target"
exec cargo fuzz run -O -a "$target" "corpus/$target" "seeds/$target" -- \
  -max_total_time="$seconds" -max_len="$max_len" -rss_limit_mb=3000 -timeout=30 "$@"
