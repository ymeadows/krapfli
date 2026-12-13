#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Run Anneal verification for krapfli on an Apple Silicon Mac via a native
# arm64 Linux container. See docs/development/VERIFICATION.md ("How to run") for background.
#
# Why this exists: Anneal 0.2.0-alpha only ships an x86_64 Linux toolchain,
# its MIR capture refuses to run on macOS, and Docker Desktop's QEMU x86_64
# emulation segfaults inside rustc. So we build Anneal's omnibus toolchain for
# aarch64-linux with Nix (patched; see flake-aarch64-linux.patch) and run it
# in an arm64 Ubuntu 24.04 container. Capture still targets
# x86_64-unknown-linux-gnu (Anneal's only Profile v1/v2 target).
#
# Usage:
#   verification/anneal/run-in-docker.sh build-toolchain   # ~5 min, once
#   verification/anneal/run-in-docker.sh verify <proof-dir> [--fast-check]
#     e.g. verify verification/proofs/kraft_sum
#   verification/anneal/run-in-docker.sh verify-all
#     runs Anneal on every directory under verification/proofs/ that has a
#     request.json (extra flags from an optional anneal.args file), checks
#     every Model.lean there with the pinned Lean, and exits nonzero if
#     anything fails
#   verification/anneal/run-in-docker.sh check-model <path/to/Model.lean>
#
# Environment:
#   ANNEAL_WORK  scratch dir for the Anneal checkout and archive
#                (default: $HOME/.cache/krapfli-anneal)
#   ANNEAL_CPUS  CPU limit for the containers (default: 3)
set -euo pipefail

ANNEAL_REPO=https://github.com/google/anneal
ANNEAL_COMMIT=dbba5c884b1959f3312962075b0b99dc74581723
ANNEAL_WORK=${ANNEAL_WORK:-$HOME/.cache/krapfli-anneal}
CONTAINER=krapfli-anneal-verify
HERE=$(cd "$(dirname "$0")" && pwd)
REPO_ROOT=$(cd "$HERE/../.." && pwd)
ARCHIVE="$ANNEAL_WORK/omnibus-aarch64-linux.tar.zst"
ANNEAL_CPUS=${ANNEAL_CPUS:-3}

build_toolchain() {
  mkdir -p "$ANNEAL_WORK"
  if [ ! -d "$ANNEAL_WORK/anneal/.git" ]; then
    git clone "$ANNEAL_REPO" "$ANNEAL_WORK/anneal"
  fi
  git -C "$ANNEAL_WORK/anneal" fetch origin
  git -C "$ANNEAL_WORK/anneal" checkout --force "$ANNEAL_COMMIT"
  git -C "$ANNEAL_WORK/anneal" apply "$HERE/flake-aarch64-linux.patch"
  docker run --rm --platform linux/arm64 --cpus "$ANNEAL_CPUS" \
    -v "$ANNEAL_WORK:/w" nixos/nix:latest sh -c '
      set -e
      git config --global --add safe.directory "*"
      rm -rf /root/anneal && cp -R /w/anneal /root/anneal && cd /root/anneal
      nix --extra-experimental-features "nix-command flakes" build \
        .#omnibus-archive --max-jobs 1 --cores '"$ANNEAL_CPUS"' --out-link /root/omnibus -L
      cp -L /root/omnibus /w/omnibus-aarch64-linux.tar.zst'
  git -C "$ANNEAL_WORK/anneal" checkout --force "$ANNEAL_COMMIT"
  echo "archive: $ARCHIVE"
}

ensure_container() {
  if ! docker inspect "$CONTAINER" >/dev/null 2>&1; then
    test -f "$ARCHIVE" || { echo "run build-toolchain first" >&2; exit 2; }
    # --privileged lets Anneal's bubblewrap sandbox (ExecSeal Tier 1) start.
    docker run -d --name "$CONTAINER" --platform linux/arm64 --privileged \
      --cpus "$ANNEAL_CPUS" -e CARGO_BUILD_JOBS="$ANNEAL_CPUS" \
      -v "$ANNEAL_WORK:/w:ro" -v "$REPO_ROOT:/repo:ro" ubuntu:24.04 sleep infinity
    docker exec "$CONTAINER" bash -c "
      set -e
      apt-get update -qq
      DEBIAN_FRONTEND=noninteractive apt-get install -y -qq \
        curl ca-certificates build-essential bubblewrap zstd git >/dev/null
      curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/dev/null
      git config --global --add safe.directory '*'
      git clone -q /w/anneal /root/anneal
      cd /root/anneal && git checkout -q $ANNEAL_COMMIT
      ~/.cargo/bin/cargo build --locked --release -p cargo-anneal
      ./target/release/cargo-anneal anneal setup \
        --local-archive /w/omnibus-aarch64-linux.tar.zst --clear-old </dev/null"
  fi
}

verify() {
  local rel=${1%/}; shift
  ensure_container
  test -f "$REPO_ROOT/$rel/request.json" || { echo "no request.json in $rel" >&2; return 2; }
  # Copy the verified crate and verification/ with their repository layout so
  # that every request's relative source_root resolves inside the container.
  docker exec "$CONTAINER" bash -c "
    set -e
    rm -rf /root/run && mkdir -p /root/run/crates
    cp -R /repo/verification /root/run/verification
    if [ -d /repo/crates/krapfli-verified ]; then
      cp -R /repo/crates/krapfli-verified /root/run/crates/krapfli-verified
      rm -rf /root/run/crates/krapfli-verified/target
    fi"
  # Optional per-proof extra flags (one line, e.g. `--lean-memory-mb 6144`).
  local extra=()
  if [ -f "$REPO_ROOT/$rel/anneal.args" ]; then
    read -r -a extra < "$REPO_ROOT/$rel/anneal.args"
  fi
  local rc=0
  docker exec "$CONTAINER" bash -c "
    set -e
    cd /root/run/$rel
    if [ \"\${1:-}\" = --fast-check ]; then
      /root/anneal/target/release/cargo-anneal anneal verify --request request.json \"\$@\"
    else
      /root/anneal/target/release/cargo-anneal anneal verify --request request.json \
        --receipt-out /root/run/receipt.json --timing-sidecar-out /root/run/timing.json \"\$@\"
    fi" -- "$@" ${extra[@]+"${extra[@]}"} || rc=$?
  if [ "${1:-}" != --fast-check ] && [ "$rc" -eq 0 ]; then
    docker cp "$CONTAINER:/root/run/receipt.json" "$REPO_ROOT/$rel/receipt.json"
    docker cp "$CONTAINER:/root/run/timing.json" "$REPO_ROOT/$rel/timing.json"
    echo "receipt written to $rel/receipt.json"
  fi
  return "$rc"
}

# Check a plain Lean 4 model file (core library only) with the Lean binary of
# Anneal's pinned toolchain. Fails on any error, on `sorry`, and on any axiom
# outside Lean's three standard ones (propext, Classical.choice, Quot.sound).
check_model() {
  local rel=$1 out rc=0
  ensure_container
  out=$(docker exec "$CONTAINER" bash -c '
    T=$(ls -d /root/.cache/anneal/toolchain/*/ | head -n 1)
    LEAN_PATH=$T/lean/lib/lean "$T/lean/bin/lean" "/repo/$1" 2>&1' -- "$rel") || rc=$?
  printf '%s\n' "$out" | grep -E "error|sorry|axioms" || true
  if [ "$rc" -ne 0 ] || printf '%s\n' "$out" | grep -qE "error|sorryAx|declaration uses .sorry."; then
    return 1
  fi
  # Every "depends on axioms: [...]" list may name only the standard axioms.
  if printf '%s\n' "$out" | sed -n 's/.*depends on axioms: \[\(.*\)\]/\1/p' | tr ',' '\n' |
    sed 's/^ *//' | grep -vqE '^(propext|Classical\.choice|Quot\.sound)$'; then
    echo "unexpected axiom in $rel" >&2
    return 1
  fi
}

verify_all() {
  local failed=() dir rel start
  for dir in "$REPO_ROOT"/verification/proofs/*/; do
    rel=${dir#"$REPO_ROOT"/}
    rel=${rel%/}
    if [ -f "$dir/request.json" ]; then
      start=$SECONDS
      if verify "$rel"; then
        echo "PASS anneal $rel ($((SECONDS - start)) s)"
      else
        echo "FAIL anneal $rel ($((SECONDS - start)) s)"
        failed+=("$rel")
      fi
    fi
    if [ -f "$dir/Model.lean" ]; then
      start=$SECONDS
      if check_model "$rel/Model.lean"; then
        echo "PASS model $rel/Model.lean ($((SECONDS - start)) s)"
      else
        echo "FAIL model $rel/Model.lean ($((SECONDS - start)) s)"
        failed+=("$rel/Model.lean")
      fi
    fi
  done
  if [ "${#failed[@]}" -ne 0 ]; then
    echo "verify-all: ${#failed[@]} failure(s): ${failed[*]}" >&2
    exit 1
  fi
  echo "verify-all: all proofs verified"
}

case "${1:-}" in
  build-toolchain) build_toolchain ;;
  verify) shift; verify "$@" ;;
  verify-all) verify_all ;;
  check-model) shift; check_model "$@" ;;
  *) sed -n '2,29p' "$0"; exit 2 ;;
esac
