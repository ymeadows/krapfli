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
  ./run_target.sh "$t" "$T" -print_final_stats=1 -fork=1 -ignore_crashes=1 -ignore_ooms=1 \
    -ignore_timeouts=1 > "logs/$t.$TAG.log" 2>&1 &
done
wait
