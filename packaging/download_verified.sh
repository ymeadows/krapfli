#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Download files of a release and check the signed provenance of each: built by build.yml of
# this repository, from this tag, on a GitHub-hosted runner. Fails if any check fails.
# Usage: download_verified.sh TAG PATTERN DIR (needs gh)
set -euo pipefail

repo=ymeadows/krapfli tag="$1" pattern="$2" dir="$3"
gh release download "$tag" --repo "$repo" --pattern "$pattern" --dir "$dir"
for file in "$dir"/*; do
  gh attestation verify "$file" --repo "$repo" \
    --signer-workflow "$repo/.github/workflows/build.yml" \
    --source-ref "refs/tags/$tag" --deny-self-hosted-runners
done
