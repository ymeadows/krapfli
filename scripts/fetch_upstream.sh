#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Clone google/brotli at the pinned commit and build the reference CLI plus the
# refenc parameter-exposing encoder tool. Idempotent.
set -euo pipefail

PIN_COMMIT="db24a98aed38a16de78cc05ca15cdd8dc2a0d92d"
PIN_TAG="v1.2.1"
REPO_URL="https://github.com/google/brotli.git"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="$ROOT/third_party/brotli-upstream"
OUT="$ROOT/third_party/build/ref"
CC_BIN="${CC:-cc}"
CFLAGS_COMMON=(-O2 -DNDEBUG)

mkdir -p "$ROOT/third_party" "$OUT"

if [[ ! -d "$SRC/c" ]]; then
  echo "cloning $REPO_URL ($PIN_TAG) into $SRC"
  git clone --quiet "$REPO_URL" "$SRC"
  git -C "$SRC" checkout --quiet "$PIN_COMMIT"
fi

if [[ -d "$SRC/.git" ]]; then
  HEAD_COMMIT="$(git -C "$SRC" rev-parse HEAD)"
  if [[ "$HEAD_COMMIT" != "$PIN_COMMIT" ]]; then
    echo "error: $SRC is at $HEAD_COMMIT, expected $PIN_COMMIT" >&2
    exit 1
  fi
fi

SRC_FILES=("$SRC"/c/common/*.c "$SRC"/c/dec/*.c "$SRC"/c/enc/*.c)

build_if_stale() {
  local target="$1"; shift
  if [[ -x "$target" ]]; then
    local stale=0 f
    for f in "$@"; do
      if [[ "$f" -nt "$target" ]]; then stale=1; break; fi
    done
    if [[ $stale -eq 0 ]]; then
      echo "up to date: $target"
      return 0
    fi
  fi
  return 1
}

# Reference CLI. Uses c/tools/brotli.c plus the library sources.
if ! build_if_stale "$OUT/brotli" "${SRC_FILES[@]}" "$SRC/c/tools/brotli.c"; then
  echo "building $OUT/brotli"
  "$CC_BIN" "${CFLAGS_COMMON[@]}" -I"$SRC/c/include" -o "$OUT/brotli" \
    "$SRC/c/tools/brotli.c" "${SRC_FILES[@]}" -lm
fi

# refenc: all public encoder parameters on the command line.
if ! build_if_stale "$OUT/refenc" "${SRC_FILES[@]}" "$ROOT/bench/native/refenc.c"; then
  echo "building $OUT/refenc"
  "$CC_BIN" "${CFLAGS_COMMON[@]}" -I"$SRC/c/include" -o "$OUT/refenc" \
    "$ROOT/bench/native/refenc.c" "${SRC_FILES[@]}" -lm
fi

# Optional: dropbox/rust-brotli CLI, used as an extra comparison encoder.
if [[ "${1:-}" == "--with-rust-brotli" ]]; then
  RB_ROOT="$ROOT/third_party/build/rust-brotli"
  if [[ ! -x "$RB_ROOT/bin/brotli" ]]; then
    echo "installing rust-brotli CLI into $RB_ROOT"
    cargo install brotli --version 9.1.5 --locked --root "$RB_ROOT"
  else
    echo "up to date: $RB_ROOT/bin/brotli"
  fi
fi

echo "reference CLI: $("$OUT/brotli" --version)"
echo "refenc:        $OUT/refenc"
