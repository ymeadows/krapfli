#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Check, or with --fix add, the SPDX license line in every tracked source file.

The line must be in the first three lines of the file (after a shebang, if any).
Vendored third-party code keeps its own license notices and is skipped.
"""

import subprocess
import sys
from pathlib import Path

TAG = "SPDX-License-Identifier: MIT"
PREFIX = {
    ".rs": "//", ".js": "//", ".cjs": "//", ".mjs": "//", ".ts": "//", ".c": "//",
    ".py": "#", ".sh": "#", ".yml": "#", ".toml": "#",
    ".lean": "--",
}
SKIP_PARTS = ("vendor/", "scripts/lint_canary/", "supply-chain/", "tests/conformance/", "corpus/", "fuzz/seeds/", "bench/results/")


def tracked(root: Path) -> list[Path]:
    out = subprocess.run(
        ["git", "ls-files"], cwd=root, check=True, capture_output=True, text=True
    ).stdout
    return [
        root / line
        for line in out.splitlines()
        if Path(line).suffix in PREFIX and not any(part in line for part in SKIP_PARTS)
    ]


def has_tag(lines: list[str]) -> bool:
    return any(TAG in line for line in lines[:3])


def add_tag(path: Path, lines: list[str]) -> None:
    line = f"{PREFIX[path.suffix]} {TAG}\n"
    at = 1 if lines and lines[0].startswith("#!") else 0
    path.write_text("".join(lines[:at] + [line] + lines[at:]), encoding="utf-8")


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    fix = "--fix" in sys.argv[1:]
    missing = []
    for path in tracked(root):
        if path.is_symlink() or not path.is_file():
            continue
        lines = path.read_text(encoding="utf-8").splitlines(keepends=True)
        if has_tag(lines):
            continue
        if fix:
            add_tag(path, lines)
        else:
            missing.append(path.relative_to(root))
    for path in missing:
        print(f"missing SPDX line: {path}")
    if missing:
        print(f"{len(missing)} file(s) lack '{TAG}'. Run scripts/check_spdx.py --fix.")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
