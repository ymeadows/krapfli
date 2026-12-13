#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Measure coverage with cargo-llvm-cov and enforce the docs/development/PROJECT_REQUIREMENTS.md 8.2 thresholds:
# line >= 95%, region >= 90%, and, by decision D-002 in docs/development/EXPERIMENTS.md,
# function >= 97% and critical modules >= 96% lines each. The original goals of 100% for the last
# two stay as goals; raise these floors as coverage rises and never lower them without a decision.
#
# Environment (defaults in parentheses):
#   MIN_LINES (95)  MIN_REGIONS (90)  MIN_FUNCTIONS (97)  MIN_CRITICAL_LINES (96)
#   COVERAGE_OUT (target/coverage)   directory for summary.json, lcov.info, and the HTML report
#   WARN_ONLY=1     report but never fail (use to measure a baseline)
#   KRAPFLI_REF_FILTER  forwarded to the krapfli reference test matrix; set it to a narrow value
#                       (for example "alice") for a quick local run. CI leaves it unset.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

MIN_LINES="${MIN_LINES:-95}"
MIN_REGIONS="${MIN_REGIONS:-90}"
MIN_FUNCTIONS="${MIN_FUNCTIONS:-97}"
MIN_CRITICAL_LINES="${MIN_CRITICAL_LINES:-96}"
OUT="${COVERAGE_OUT:-target/coverage}"
# Generated code and the thin CLI main are the only exclusions the requirements allow.
IGNORE='crates/krapfli-cli/src/main\.rs'

mkdir -p "$OUT"
cargo llvm-cov clean --workspace
cargo llvm-cov --no-report --workspace --all-features
cargo llvm-cov report --ignore-filename-regex "$IGNORE" --json --summary-only --output-path "$OUT/summary.json"
cargo llvm-cov report --ignore-filename-regex "$IGNORE" --lcov --output-path "$OUT/lcov.info"
cargo llvm-cov report --ignore-filename-regex "$IGNORE" --html --output-dir "$OUT/html" >/dev/null

# Built-in thresholds for lines and regions; the script adds functions and critical modules.
rc=0
if [[ "${WARN_ONLY:-0}" != "1" ]]; then
  cargo llvm-cov report --ignore-filename-regex "$IGNORE" \
    --fail-under-lines "$MIN_LINES" --fail-under-regions "$MIN_REGIONS" >/dev/null || rc=1
fi
warn=()
if [[ "${WARN_ONLY:-0}" == "1" ]]; then warn=(--warn-only); fi
python3 scripts/check_coverage.py "$OUT/summary.json" \
  --lines "$MIN_LINES" --regions "$MIN_REGIONS" --functions "$MIN_FUNCTIONS" \
  --critical-lines "$MIN_CRITICAL_LINES" ${warn[@]+"${warn[@]}"} || rc=1
exit "$rc"
