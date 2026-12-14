#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Greedy seed selection for a cargo-fuzz target.

Usage: select_seeds.py BINARY SOURCE_DIR OUT_DIR [--max-files N] [--max-bytes B]
                       [--max-len L] [--require DIR_OR_FILE ...]

Runs BINARY (a libFuzzer binary built by `cargo fuzz build`) in merge mode over SOURCE_DIR
to get the code edges each input covers, then copies into OUT_DIR the input that adds the
most uncovered edges, repeatedly, until no input adds any, or
the file or byte limit is reached. Inputs given with --require are copied first. Files are
named by the SHA-1 of their contents, as libFuzzer names corpus entries.

This keeps a committed seed corpus small (the default limits are 200 files and 1 MB) while
covering nearly everything the full local corpus covers. Not run in CI.
"""

import argparse
import hashlib
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

def features(binary: str, files: list[Path], max_len: int) -> dict[Path, set[int]]:
    """Edge-coverage features per input, taken from libFuzzer's merge control file."""
    with tempfile.TemporaryDirectory() as d:
        src, out, ctl = Path(d) / "src", Path(d) / "out", Path(d) / "ctl"
        src.mkdir()
        out.mkdir()
        names: dict[str, Path] = {}
        for p in files:
            name = hashlib.sha1(p.read_bytes()).hexdigest()
            shutil.copy(p, src / name)
            names[name] = p
        subprocess.run(
            [binary, "-merge=1", "-use_counters=0", f"-merge_control_file={ctl}",
             f"-max_len={max_len}", "-timeout=60", str(out), str(src)],
            capture_output=True,
        )
        lines = ctl.read_text().splitlines()
        n = int(lines[0])
        order = [names[Path(x).name] for x in lines[2 : 2 + n]]
        feats: dict[Path, set[int]] = {p: set() for p in order}
        for line in lines[2 + n :]:
            parts = line.split()
            if parts and parts[0] == "FT":
                feats[order[int(parts[1])]] = {int(x) for x in parts[2:]}
        return feats


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("binary")
    ap.add_argument("source", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--max-files", type=int, default=200)
    ap.add_argument("--max-bytes", type=int, default=1_000_000)
    ap.add_argument("--max-len", type=int, default=1 << 20)
    ap.add_argument("--require", type=Path, nargs="*", default=[])
    a = ap.parse_args()

    required: list[Path] = []
    for r in a.require:
        required += sorted(p for p in r.rglob("*") if p.is_file()) if r.is_dir() else [r]
    cands = sorted(p for p in a.source.iterdir() if p.is_file() and p.stat().st_size <= a.max_len)
    feats = features(a.binary, required + cands, a.max_len)
    a.out.mkdir(parents=True, exist_ok=True)
    have: set[int] = set()
    files = 0
    size = 0

    def take(p: Path) -> None:
        nonlocal files, size
        data = p.read_bytes()
        (a.out / hashlib.sha1(data).hexdigest()).write_bytes(data)
        files += 1
        size += len(data)

    for p in required:
        take(p)
        have |= feats.get(p, set())
    pool = {p: f for p, f in feats.items() if p not in set(required)}
    while files < a.max_files and size < a.max_bytes and pool:
        best = max(pool, key=lambda p: (len(pool[p] - have), -p.stat().st_size))
        gain = len(pool[best] - have)
        if gain == 0 or size + best.stat().st_size > a.max_bytes:
            break
        take(best)
        have |= pool.pop(best)
    total = set().union(*feats.values()) if feats else set()
    print(f"{files} files, {size} bytes; covers {len(have)} of {len(total)} edges", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
