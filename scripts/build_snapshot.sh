#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Build a frozen snapshot of the krapfli CLI from a commit, for the benchmark harness.
#
# Usage: scripts/build_snapshot.sh [--force] COMMIT NAME
#
# Checks COMMIT out into a temporary `git worktree`, builds `krapfli-cli` in release mode there,
# and copies the binary to third_party/build/NAME/krapfli (the path bench/encoders.toml expects,
# for example NAME=krapfli-snap6). The worktree is removed on exit, also after an error.
# An existing snapshot is never overwritten unless --force is given.
set -euo pipefail

usage() {
  echo "usage: $0 [--force] COMMIT NAME" >&2
  exit 2
}

force=0
args=()
for a in "$@"; do
  case "$a" in
    --force) force=1 ;;
    -h | --help) usage ;;
    -*) echo "unknown option: $a" >&2; usage ;;
    *) args+=("$a") ;;
  esac
done
[[ ${#args[@]} -eq 2 ]] || usage
commit="${args[0]}"
name="${args[1]}"

if [[ ! "$name" =~ ^[A-Za-z0-9._-]+$ || "$name" == . || "$name" == .. ]]; then
  echo "error: NAME must be a plain directory name (letters, digits, '.', '_', '-'): $name" >&2
  exit 2
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dest_dir="$root/third_party/build/$name"
dest="$dest_dir/krapfli"

if [[ -e "$dest" && $force -eq 0 ]]; then
  echo "error: $dest already exists; pass --force to replace it" >&2
  exit 1
fi

full="$(git -C "$root" rev-parse --verify --quiet "$commit^{commit}")" || {
  echo "error: not a commit in this repository: $commit" >&2
  exit 1
}

tmp="$(mktemp -d "${TMPDIR:-/tmp}/krapfli-snapshot.XXXXXX")"
worktree="$tmp/src"

cleanup() {
  git -C "$root" worktree remove --force "$worktree" >/dev/null 2>&1 || true
  git -C "$root" worktree prune >/dev/null 2>&1 || true
  rm -rf "$tmp"
}
trap cleanup EXIT

echo "checking out $full into a temporary worktree"
git -C "$root" worktree add --detach "$worktree" "$full" >/dev/null

# The build gets its own target directory inside the temporary directory so that it never
# touches the main checkout's target/.
echo "building krapfli-cli (release)"
(cd "$worktree" && CARGO_TARGET_DIR="$tmp/target" cargo build --release --locked -p krapfli-cli)

built="$tmp/target/release/krapfli"
if [[ ! -x "$built" ]]; then
  echo "error: build did not produce $built" >&2
  exit 1
fi

mkdir -p "$dest_dir"
cp "$built" "$dest.tmp"
mv -f "$dest.tmp" "$dest"
echo "wrote $dest (commit $full)"
