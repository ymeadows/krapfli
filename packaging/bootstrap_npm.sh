#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# One-time npm setup, run by hand by a maintainer after `npm login`.
#
# npm accepts a trusted publisher only for a package that exists, so this publishes an empty
# placeholder for each name and then trusts publish.yml to stage the real versions, which a maintainer approves. npm drops
# a trusted publisher that has not published within 2 days, so release soon afterward.
# Safe to run again: it skips names that exist and publishers that are configured.
set -euo pipefail

packages=(
  @ymeadows/krapfli-linux-x64 @ymeadows/krapfli-linux-arm64
  @ymeadows/krapfli-darwin-x64 @ymeadows/krapfli-darwin-arm64
  krapfli vite-plugin-krapfli krapfli-webpack-plugin
)
if [ ! -t 0 ] || [ ! -t 1 ]; then
  echo "Run this in a terminal window: npm has to ask for two-factor authentication." >&2
  exit 1
fi
echo "Logged in to npm as $(npm whoami)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"

for name in "${packages[@]}"; do
  if npm view "$name" name >/dev/null 2>&1; then
    echo "$name exists"
    continue
  fi
  printf '{"name":"%s","version":"0.0.0-bootstrap.0","description":"Placeholder. The first real release follows.","license":"MIT","repository":{"type":"git","url":"git+https://github.com/ymeadows/krapfli.git"}}\n' "$name" > package.json
  echo "Placeholder for the krapfli project: https://github.com/ymeadows/krapfli" > README.md
  npm publish --access public --tag bootstrap
done

failed=0
for name in "${packages[@]}"; do
  if grep -q 'publish.yml' <<< "$(npm trust list "$name" --json 2>/dev/null)"; then
    echo "$name already trusts publish.yml"
    continue
  fi
  npm trust github "$name" --file publish.yml --repo ymeadows/krapfli --env npm --allow-stage-publish --yes || { echo "FAILED: $name" >&2; failed=1; }
  sleep 2 # npm asks for a pause between calls to stay under its rate limit
done
if [ "$failed" = 1 ]; then
  echo "Some publishers were not added. If npm said one already exists, that package is fine." >&2
  exit 1
fi
echo "Done. Publish a release within 2 days."
