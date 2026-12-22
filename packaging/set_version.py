#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Set the version of every crate and npm package: packaging/set_version.py X.Y.Z"""

import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def substitute(path: Path, pattern: str, version: str) -> None:
    text, count = re.subn(pattern, rf"\g<1>{version}\g<2>", path.read_text(encoding="utf-8"), flags=re.M)
    if count:
        path.write_text(text, encoding="utf-8")


def main() -> int:
    if len(sys.argv) != 2 or not re.fullmatch(r"\d+\.\d+\.\d+", sys.argv[1]):
        raise SystemExit(__doc__)
    version = sys.argv[1]
    substitute(ROOT / "Cargo.toml", r'^(version = ")[^"]+(")$', version)
    for manifest in sorted((ROOT / "crates").glob("*/Cargo.toml")):
        substitute(manifest, r'^(krapfli[\w-]* = \{ path = "[^"]+", version = ")[^"]+(")', version)
    for name in ("node", "vite", "webpack"):
        manifest = ROOT / "integrations" / name / "package.json"
        substitute(manifest, r'^(  "version": ")[^"]+(",)$', version)
        substitute(manifest, r'^(    "krapfli": "\^)[^"]+(")$', version)
    for directory, command in (
        (ROOT, ["cargo", "update", "--workspace", "--offline"]),
        (ROOT / "fuzz", ["cargo", "update", "--workspace", "--offline"]),
        (ROOT / "integrations", ["npm", "install", "--package-lock-only", "--ignore-scripts"]),
    ):
        subprocess.run(command, cwd=directory, check=True)
    # The man page names the version.
    subprocess.run(
        ["cargo", "test", "--release", "-p", "krapfli-cli", "--lib", "docgen"],
        cwd=ROOT, check=True, env={**os.environ, "KRAPFLI_BLESS": "1"},
    )
    print(f"Set to {version}. Now update CHANGELOG.md.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
