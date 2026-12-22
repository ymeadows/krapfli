#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Build every package from one local binary, then install and run the npm and Python ones.
# Usage: test_packages.sh PATH_TO_KRAPFLI
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
binary="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/dist" "$work/tarballs" "$work/project"

# Stand-in archives: the local binary under every target name. Only the host's package is run.
for target in {x86_64,aarch64}-{unknown-linux-musl,apple-darwin}; do
  name="krapfli-v$version-$target"
  mkdir "$work/$name"
  cp "$binary" "$root/LICENSE" "$root/THIRD_PARTY_NOTICES.md" "$root/docs/krapfli.1" "$work/$name/"
  tar -czf "$work/dist/$name.tar.gz" -C "$work" "$name"
done
python3 "$root/packaging/build_packages.py" all --version "$version" --dist "$work/dist" --out "$work/out"

for package in "$work"/out/npm/*/; do npm pack --silent --pack-destination "$work/tarballs" "$package"; done
cd "$work/project"
unset KRAPFLI_BIN
platform="$(node -p '`${process.platform}-${process.arch}`')"
echo '{"private":true}' > package.json
# The other platforms' packages are not in the registry before a release, so omit them.
npm install --silent --no-audit --no-fund --omit=optional --legacy-peer-deps \
  "$work/tarballs/ymeadows-krapfli-$platform-$version.tgz" "$work/tarballs/krapfli-$version.tgz" \
  "$work/tarballs/vite-plugin-krapfli-$version.tgz" "$work/tarballs/krapfli-webpack-plugin-$version.tgz"
[ "$(npx --no-install krapfli --version)" = "krapfli $version" ]
mkdir site
cp "$root/README.md" site/a.txt
npx --no-install krapfli-dir site --effort 1
test -s site/a.txt.br
node --input-type=module -e 'await import("vite-plugin-krapfli"); await import("krapfli-webpack-plugin")'

python3 -m venv "$work/venv"
"$work/venv/bin/pip" install --quiet --disable-pip-version-check --no-index --find-links "$work/out/wheels" krapfli
[ "$("$work/venv/bin/krapfli" --version)" = "krapfli $version" ]
echo "packages: ok"
