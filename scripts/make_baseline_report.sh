#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Regenerate bench/reports/BASELINE.md (summary) plus the full per-file reports from the
# committed baseline result files. The narrative parts live in bench/reports/baseline-intro.md
# and bench/reports/baseline-outro.md and are hand-written.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/bench"
R="results"
OUT="reports"
mkdir -p "$OUT"

bench() { uv run --quiet krapfli-bench "$@"; }

for split in dev heldout; do
  files=("$R/baseline-$split-ref.json" "$R/baseline-$split-search.json")
  bench report "${files[@]}" --baseline ref-q11 --title "Baseline report: $split split" \
    --out "$OUT/baseline-$split.md"
done

# enwik8 (large, optional) is reported on its own so the split aggregates stay comparable.
if [[ -f "$R/baseline-dev-large.json" ]]; then
  bench report "$R/baseline-dev-large.json" --baseline ref-q11 \
    --title "Baseline report: enwik8 (large, dev split)" --out "$OUT/baseline-dev-large.md"
fi

{
  cat "$OUT/baseline-intro.md"
  for split in dev heldout; do
    files=("$R/baseline-$split-ref.json" "$R/baseline-$split-search.json")
    echo
    echo "## Split: $split"
    echo
    bench report "${files[@]}" --baseline ref-q11 --heading-offset 1 \
      --sections encoders aggregate timing category failures
  done
  echo
  cat "$OUT/baseline-outro.md"
} > "$OUT/BASELINE.md"
echo "wrote $OUT/BASELINE.md, $OUT/baseline-dev.md, $OUT/baseline-heldout.md, $OUT/baseline-dev-large.md"
