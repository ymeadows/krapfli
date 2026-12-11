#!/usr/bin/env bash
# Run Anneal verification for krapfli on an Apple Silicon Mac via a native
# arm64 Linux container. See VERIFICATION.md ("How to run") for background.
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
#     e.g. verify verification/spike/proofs/kraft_contribution
#
# Environment:
#   ANNEAL_WORK  scratch dir for the Anneal checkout and archive
#                (default: $HOME/.cache/krapfli-anneal)
set -euo pipefail

ANNEAL_REPO=https://github.com/google/anneal
ANNEAL_COMMIT=dbba5c884b1959f3312962075b0b99dc74581723
ANNEAL_WORK=${ANNEAL_WORK:-$HOME/.cache/krapfli-anneal}
CONTAINER=krapfli-anneal-verify
HERE=$(cd "$(dirname "$0")" && pwd)
REPO_ROOT=$(cd "$HERE/../.." && pwd)
ARCHIVE="$ANNEAL_WORK/omnibus-aarch64-linux.tar.zst"

build_toolchain() {
  mkdir -p "$ANNEAL_WORK"
  if [ ! -d "$ANNEAL_WORK/anneal/.git" ]; then
    git clone "$ANNEAL_REPO" "$ANNEAL_WORK/anneal"
  fi
  git -C "$ANNEAL_WORK/anneal" fetch origin
  git -C "$ANNEAL_WORK/anneal" checkout --force "$ANNEAL_COMMIT"
  git -C "$ANNEAL_WORK/anneal" apply "$HERE/flake-aarch64-linux.patch"
  docker run --rm --platform linux/arm64 \
    -v "$ANNEAL_WORK:/w" nixos/nix:latest sh -c '
      set -e
      git config --global --add safe.directory "*"
      rm -rf /root/anneal && cp -R /w/anneal /root/anneal && cd /root/anneal
      nix --extra-experimental-features "nix-command flakes" build \
        .#omnibus-archive --max-jobs 2 --cores 8 --out-link /root/omnibus -L
      cp -L /root/omnibus /w/omnibus-aarch64-linux.tar.zst'
  git -C "$ANNEAL_WORK/anneal" checkout --force "$ANNEAL_COMMIT"
  echo "archive: $ARCHIVE"
}

ensure_container() {
  if ! docker inspect "$CONTAINER" >/dev/null 2>&1; then
    test -f "$ARCHIVE" || { echo "run build-toolchain first" >&2; exit 2; }
    # --privileged lets Anneal's bubblewrap sandbox (ExecSeal Tier 1) start.
    docker run -d --name "$CONTAINER" --platform linux/arm64 --privileged \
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
  local rel=$1; shift
  ensure_container
  local name; name=$(basename "$rel")
  docker exec "$CONTAINER" bash -c "
    set -e
    rm -rf /root/run && mkdir -p /root/run
    # Copy the spike crate so the request's relative source_root resolves.
    cp -R /repo/$(dirname "$(dirname "$rel")") /root/run/crate
    cd /root/run/crate/proofs/$name
    if [ \"\${1:-}\" = --fast-check ]; then
      /root/anneal/target/release/cargo-anneal anneal verify --request request.json --fast-check
    else
      /root/anneal/target/release/cargo-anneal anneal verify --request request.json \
        --receipt-out /root/run/receipt.json --timing-sidecar-out /root/run/timing.json
    fi" -- "$@"
  if [ "${1:-}" != --fast-check ]; then
    docker cp "$CONTAINER:/root/run/receipt.json" "$REPO_ROOT/$rel/receipt.json"
    docker cp "$CONTAINER:/root/run/timing.json" "$REPO_ROOT/$rel/timing.json"
    echo "receipt written to $rel/receipt.json"
  fi
}

case "${1:-}" in
  build-toolchain) build_toolchain ;;
  verify) shift; verify "$@" ;;
  *) sed -n '2,20p' "$0"; exit 2 ;;
esac
