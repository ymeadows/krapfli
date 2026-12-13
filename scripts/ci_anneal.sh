#!/usr/bin/env bash
# Anneal verification gate for x86-64 Linux CI (docs/development/PROJECT_REQUIREMENTS.md 8.1, docs/development/VERIFICATION.md 4).
#
# PLACEHOLDER: the published cargo-anneal alpha is the only supported route on Linux x86-64.
# The script discovers every proof request under verification/**/proofs/*/request.json, runs
# `cargo anneal verify` on it with the pinned release, and fails if any proof stops checking or
# if a receipt contains `sorry`. When no request exists, it exits 0 with a notice.
#
# Environment:
#   ANNEAL_VERSION   cargo-anneal release to install (default: 0.2.0-alpha.18, as pinned in
#                    docs/development/VERIFICATION.md section 2)
#   ANNEAL_OUT       receipt output directory (default: target/anneal)
#   ANNEAL_ROOT      directory to search for proofs (default: verification)
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

ANNEAL_VERSION="${ANNEAL_VERSION:-0.2.0-alpha.18}"
ANNEAL_OUT="${ANNEAL_OUT:-target/anneal}"
ANNEAL_ROOT="${ANNEAL_ROOT:-verification}"

requests=()
while IFS= read -r r; do requests+=("$r"); done < <(find "$ANNEAL_ROOT" -path '*/proofs/*/request.json' -type f | sort)

if [[ ${#requests[@]} -eq 0 ]]; then
  echo "no Anneal proof requests under $ANNEAL_ROOT; nothing to verify (placeholder)"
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

mkdir -p "$ANNEAL_OUT"
failed=0
for r in "${requests[@]}"; do
  name="$(basename "$(dirname "$r")")"
  echo "=== anneal verify $r ==="
  if ! cargo anneal verify --request "$r" --receipt-out "$ANNEAL_OUT/$name.receipt.json"; then
    echo "FAIL: proof $name no longer checks" >&2
    failed=1
    continue
  fi
  # No unreviewed axioms or sorry in merged proofs.
  if grep -R --include='*.lean' -n -w 'sorry' "$(dirname "$r")" >/dev/null 2>&1; then
    echo "FAIL: 'sorry' found in $(dirname "$r")" >&2
    failed=1
  fi
done
exit "$failed"
