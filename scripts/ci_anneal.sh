#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Proof gate for x86-64 Linux CI (docs/development/PROJECT_REQUIREMENTS.md 8.1,
# docs/development/VERIFICATION.md sections 2 to 4). This script has NOT been run on a hosted
# runner or on any machine yet; it mirrors `verification/anneal/run-in-docker.sh verify-all`.
#
# For every directory under verification/proofs/ it:
#   1. runs `cargo anneal verify --request request.json` when the directory has a request.json,
#      from inside that directory (as run-in-docker.sh does, so the request's relative
#      source_root resolves), adding the extra flags in an optional one-line `anneal.args` file
#      (for example `--lean-memory-mb 6144` for resolve_short_code), and fails if the receipt
#      cannot be produced or any .lean file in the directory contains `sorry`;
#   2. checks Model.lean, when present, as a plain Lean 4 file with the Lean binary of Anneal's
#      pinned toolchain, failing on any error, on `sorry`, and on any axiom other than
#      propext, Classical.choice, and Quot.sound.
# When no proof directory exists it exits 0 with a notice.
#
# KNOWN DISCREPANCY, not resolved here: this script installs the published
# `cargo-anneal@0.2.0-alpha.18`, but the committed proofs and receipts were checked with a
# source build of google/anneal main at commit dbba5c884b1959f3312962075b0b99dc74581723
# (`cargo-anneal 0.0.0-dev`; see docs/development/VERIFICATION.md section 2). Whether the alpha
# release accepts these proofs has not been tested. A failure here may mean the alpha differs from
# that commit, not that a proof is broken. The plain Lean check uses the toolchain that
# `cargo anneal setup` installs, which is Lean v4.35.0 for both.
#
# Environment:
#   ANNEAL_VERSION   cargo-anneal release to install (default: 0.2.0-alpha.18)
#   ANNEAL_OUT       receipt output directory (default: target/anneal)
#   ANNEAL_ROOT      directory that holds proofs/ (default: verification)
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

ANNEAL_VERSION="${ANNEAL_VERSION:-0.2.0-alpha.18}"
ANNEAL_OUT="${ANNEAL_OUT:-target/anneal}"
ANNEAL_ROOT="${ANNEAL_ROOT:-verification}"
case "$ANNEAL_OUT" in /*) ;; *) ANNEAL_OUT="$ROOT/$ANNEAL_OUT" ;; esac

proofs=()
while IFS= read -r d; do proofs+=("$d"); done < <(
  find "$ANNEAL_ROOT/proofs" -mindepth 1 -maxdepth 1 -type d \
    \( -exec test -f '{}/request.json' \; -o -exec test -f '{}/Model.lean' \; \) -print 2>/dev/null | sort
)

if [[ ${#proofs[@]} -eq 0 ]]; then
  echo "no proofs under $ANNEAL_ROOT/proofs; nothing to verify"
  exit 0
fi

if [[ "$(uname -s)-$(uname -m)" != "Linux-x86_64" ]]; then
  echo "error: Anneal's authoritative toolchain runs only on x86-64 Linux (found $(uname -sm))" >&2
  echo "use verification/anneal/run-in-docker.sh for local arm64 development" >&2
  exit 2
fi

if ! command -v cargo-anneal >/dev/null 2>&1; then
  cargo install --locked "cargo-anneal@${ANNEAL_VERSION}"
fi
cargo anneal setup --clear-old </dev/null

# Lean of Anneal's pinned toolchain, installed by `cargo anneal setup`.
toolchain=""
for t in "$HOME"/.cache/anneal/toolchain/*/; do
  if [[ -x "${t}lean/bin/lean" ]]; then toolchain="${t%/}"; break; fi
done
if [[ -z "$toolchain" ]]; then
  echo "error: no Lean binary found under ~/.cache/anneal/toolchain after 'cargo anneal setup'" >&2
  exit 2
fi

# Check a plain Lean 4 model file: no errors, no sorry, only the three standard axioms.
check_model() {
  local file=$1 out rc=0
  out="$(LEAN_PATH="$toolchain/lean/lib/lean" "$toolchain/lean/bin/lean" "$file" 2>&1)" || rc=$?
  grep -E "error|sorry|axioms" <<<"$out" || true
  if [[ "$rc" -ne 0 ]] || grep -qE "error|sorryAx|declaration uses .sorry." <<<"$out"; then
    return 1
  fi
  local axioms
  axioms="$(sed -n 's/.*depends on axioms: \[\(.*\)\]/\1/p' <<<"$out" | tr ',' '\n' | sed 's/^ *//')"
  if [[ -n "$axioms" ]] && grep -vqE '^(propext|Classical\.choice|Quot\.sound)$' <<<"$axioms"; then
    echo "unexpected axiom in $file" >&2
    return 1
  fi
}

mkdir -p "$ANNEAL_OUT"
failed=0
for d in "${proofs[@]}"; do
  name="$(basename "$d")"
  if [[ -f "$d/request.json" ]]; then
    extra=()
    if [[ -f "$d/anneal.args" ]]; then
      read -r -a extra <"$d/anneal.args"
    fi
    echo "=== anneal verify $d ${extra[*]:-} ==="
    if ! (cd "$d" && cargo anneal verify --request request.json \
      --receipt-out "$ANNEAL_OUT/$name.receipt.json" ${extra[@]+"${extra[@]}"}); then
      echo "FAIL: proof $name no longer checks" >&2
      failed=1
    elif grep -R --include='*.lean' -n -w 'sorry' "$d" >/dev/null 2>&1; then
      # No unreviewed axioms or sorry in merged proofs.
      echo "FAIL: 'sorry' found in $d" >&2
      failed=1
    fi
  fi
  if [[ -f "$d/Model.lean" ]]; then
    echo "=== lean model $d/Model.lean ==="
    if ! check_model "$d/Model.lean"; then
      echo "FAIL: model $d/Model.lean does not check" >&2
      failed=1
    fi
  fi
done
exit "$failed"
