#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Enforce krapfli coverage thresholds from a cargo-llvm-cov JSON summary.

Usage: check_coverage.py SUMMARY.json [--lines 95] [--regions 90] [--functions 100]
                         [--critical-lines 100] [--critical-list scripts/critical_modules.txt]
                         [--warn-only] [--top 15]

Produce the summary with:
  cargo llvm-cov report --json --summary-only --output-path SUMMARY.json
Totals are recomputed from the per-file entries so the thresholds apply to exactly the files
present in the report (use --ignore-filename-regex when producing it to exclude generated code
and the CLI main). cargo-llvm-cov's own --fail-under-lines/--fail-under-regions cover two of the
thresholds; this script adds function coverage, per-crate output, and the critical-module rule.
"""
import argparse
import fnmatch
import json
import re
import sys
from collections import defaultdict
from pathlib import Path


def pct(covered: int, count: int) -> float:
    return 100.0 if count == 0 else 100.0 * covered / count


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("summary")
    ap.add_argument("--lines", type=float, default=95.0)
    ap.add_argument("--regions", type=float, default=90.0)
    ap.add_argument("--functions", type=float, default=100.0)
    ap.add_argument("--critical-lines", type=float, default=100.0)
    ap.add_argument("--critical-list", default="scripts/critical_modules.txt")
    ap.add_argument("--warn-only", action="store_true")
    ap.add_argument("--top", type=int, default=15)
    args = ap.parse_args()

    data = json.load(open(args.summary))["data"][0]
    files = data["files"]
    metrics = ("lines", "regions", "functions")
    tot = {m: [0, 0] for m in metrics}
    crates = defaultdict(lambda: {m: [0, 0] for m in metrics})
    per_file = []
    for f in files:
        name = f["filename"]
        m = re.search(r"crates/([^/]+)/", name)
        crate = m.group(1) if m else "other"
        rel = name[name.index("crates/"):] if "crates/" in name else name
        for k in metrics:
            c, v = f["summary"][k]["count"], f["summary"][k]["covered"]
            tot[k][0] += c
            tot[k][1] += v
            crates[crate][k][0] += c
            crates[crate][k][1] += v
        ls = f["summary"]["lines"]
        per_file.append((rel, ls["count"] - ls["covered"], ls["percent"]))

    print(f"{'crate':16} {'lines':>8} {'regions':>8} {'funcs':>8}")
    for crate, v in sorted(crates.items()):
        print(
            f"{crate:16} {pct(v['lines'][1], v['lines'][0]):7.2f}% "
            f"{pct(v['regions'][1], v['regions'][0]):7.2f}% "
            f"{pct(v['functions'][1], v['functions'][0]):7.2f}%"
        )
    got = {k: pct(tot[k][1], tot[k][0]) for k in metrics}
    print(f"{'TOTAL':16} {got['lines']:7.2f}% {got['regions']:7.2f}% {got['functions']:7.2f}%")

    print(f"\nLargest line-coverage gaps (top {args.top} by uncovered lines):")
    for rel, missed, p in sorted(per_file, key=lambda x: -x[1])[: args.top]:
        print(f"  {missed:5} uncovered  {p:6.2f}%  {rel}")

    failures = []
    for k, want in (("lines", args.lines), ("regions", args.regions), ("functions", args.functions)):
        if got[k] + 1e-9 < want:
            failures.append(f"{k} coverage {got[k]:.2f}% is below the {want:.0f}% threshold")

    crit = []
    cl = Path(args.critical_list)
    if cl.exists():
        crit = [
            ln.strip() for ln in cl.read_text().splitlines()
            if ln.strip() and not ln.lstrip().startswith("#")
        ]
    below = []
    for rel, _, p in per_file:
        if any(fnmatch.fnmatch(rel, g) for g in crit) and p + 1e-9 < args.critical_lines:
            below.append((rel, p))
    if below:
        failures.append(f"{len(below)} critical module(s) below {args.critical_lines:.0f}% line coverage")
        for rel, p in sorted(below):
            print(f"  critical below threshold: {p:6.2f}%  {rel}")

    for msg in failures:
        print(("warning: " if args.warn_only else "FAIL: ") + msg)
    if not failures:
        print("coverage thresholds met")
    return 0 if (args.warn_only or not failures) else 1


if __name__ == "__main__":
    sys.exit(main())
