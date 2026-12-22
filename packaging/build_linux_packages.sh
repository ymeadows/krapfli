#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Build the .deb, .rpm, and .apk packages from the static Linux archives. Needs nfpm on PATH.
# Usage: build_linux_packages.sh VERSION DIST_DIR OUT_DIR
set -euo pipefail

version="$1" dist="$(cd "$2" && pwd)" out="$(cd "$3" && pwd)"
config="$(cd "$(dirname "$0")" && pwd)/nfpm.yaml"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"

for pair in x86_64:amd64 aarch64:arm64; do
  name="krapfli-v$version-${pair%%:*}-unknown-linux-musl"
  rm -rf pkgroot
  tar -xzf "$dist/$name.tar.gz"
  mv "$name" pkgroot
  gzip -9n pkgroot/krapfli.1
  # The completions are the same for both architectures, so the host's binary can print them.
  if [ ! -d completions ]; then
    mkdir completions
    host="krapfli-v$version-$(uname -m | sed 's/arm64/aarch64/')-unknown-linux-musl"
    mkdir host
    tar -xzf "$dist/$host.tar.gz" -C host
    for shell in bash zsh fish; do "host/$host/krapfli" --completions "$shell" > "completions/krapfli.$shell"; done
  fi
  cp completions/* pkgroot/
  for format in deb rpm apk; do
    NFPM_VERSION="$version" NFPM_ARCH="${pair##*:}" nfpm package -f "$config" -p "$format" -t "$out/"
  done
done
