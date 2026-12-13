#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Usage: run_all.sh SECONDS TARGET...
set -uo pipefail
export PATH=$HOME/.cargo/bin:$PATH RUSTUP_TOOLCHAIN=nightly
cd "$(dirname "$0")"
T=$1
TAG=${TAG:-r2}
shift
cargo fuzz build -O -a > logs/build.log 2>&1 || exit 1
for t in "$@"; do
  mkdir -p "corpus/$t"
  extra=""
  if [ "$t" = gen_stream ]; then extra="-max_len=4096"; fi
  if [ "$t" = ir_build ]; then extra="-max_len=8192"; fi
  cargo fuzz run -O -a "$t" "corpus/$t" -- -max_total_time="$T" -rss_limit_mb=3000 -timeout=60 \
    -print_final_stats=1 -fork=1 -ignore_crashes=1 -ignore_ooms=1 -ignore_timeouts=1 $extra > "logs/$t.$TAG.log" 2>&1 &
done
wait
