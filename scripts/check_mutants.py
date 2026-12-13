#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Enforce krapfli mutation-score thresholds from cargo-mutants outcomes.json files.

Usage: check_mutants.py OUTCOMES.json [OUTCOMES.json ...]
                        [--overall 90] [--critical 95] [--critical-list scripts/critical_modules.txt]
                        [--timeouts-as-missed] [--warn-only] [--list-missed]

Accepts one file per shard (or a single mutants.out/outcomes.json). A viable mutant is one that
is not unviable (it compiled). Score = caught / viable, where timeouts count as caught unless
--timeouts-as-missed is given (a timeout means the mutant made the test suite hang, which the
suite detected). Every surviving mutant must be killed by a new test or recorded in a reviewed
exclusion (exclude_re in .cargo/mutants.toml); this script only measures.
"""
import argparse
import fnmatch
import json
import sys
from pathlib import Path


def mutant_info(scenario):
    m = scenario["Mutant"]
    fn = (m.get("function") or {}).get("function_name", "?")
    return m["file"], m.get("name") or f"{m['file']}:{fn}", m


def score(c, mi, to, timeouts_missed):
    caught = c + (0 if timeouts_missed else to)
    missed = mi + (to if timeouts_missed else 0)
    viable = caught + missed
    return (100.0 if viable == 0 else 100.0 * caught / viable), viable


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("outcomes", nargs="+")
    ap.add_argument("--overall", type=float, default=90.0)
    ap.add_argument("--critical", type=float, default=95.0)
    ap.add_argument("--critical-list", default="scripts/critical_modules.txt")
    ap.add_argument("--timeouts-as-missed", action="store_true")
    ap.add_argument("--warn-only", action="store_true")
    ap.add_argument("--list-missed", action="store_true")
    args = ap.parse_args()

    cl = Path(args.critical_list)
    crit = []
    if cl.exists():
        crit = [l.strip() for l in cl.read_text().splitlines() if l.strip() and not l.lstrip().startswith("#")]

    def is_crit(path):
        return any(fnmatch.fnmatch(path, g) for g in crit)

    counts = {"all": [0, 0, 0, 0], "critical": [0, 0, 0, 0]}  # caught, missed, timeout, unviable
    idx = {"CaughtMutant": 0, "MissedMutant": 1, "Timeout": 2, "Unviable": 3}
    per_file = {}
    missed_list = []
    for path in args.outcomes:
        for o in json.load(open(path))["outcomes"]:
            if o["scenario"] == "Baseline" or o["summary"] not in idx:
                continue
            f, name, _ = mutant_info(o["scenario"])
            i = idx[o["summary"]]
            counts["all"][i] += 1
            pf = per_file.setdefault(f, [0, 0, 0, 0])
            pf[i] += 1
            if is_crit(f):
                counts["critical"][i] += 1
            if o["summary"] == "MissedMutant":
                missed_list.append(name)

    for label in ("all", "critical"):
        c, mi, to, un = counts[label]
        pct, viable = score(c, mi, to, args.timeouts_as_missed)
        print(f"{label:9} caught={c} missed={mi} timeout={to} unviable={un} viable={viable} score={pct:.2f}%")

    print("\nFiles with the most missed mutants:")
    for f, v in sorted(per_file.items(), key=lambda kv: -kv[1][1])[:15]:
        if v[1]:
            print(f"  {v[1]:4} missed  {f}")
    if args.list_missed:
        print("\nMissed mutants:")
        for n in sorted(missed_list):
            print("  " + n)

    failures = []
    pct, viable = score(*counts["all"][:3], args.timeouts_as_missed)
    if viable and pct + 1e-9 < args.overall:
        failures.append(f"overall mutation score {pct:.2f}% is below {args.overall:.0f}%")
    cpct, cviable = score(*counts["critical"][:3], args.timeouts_as_missed)
    if cviable and cpct + 1e-9 < args.critical:
        failures.append(f"critical-module mutation score {cpct:.2f}% is below {args.critical:.0f}%")
    if viable == 0:
        failures.append("no viable mutants found; outcomes.json files are empty or malformed")
    for m in failures:
        print(("warning: " if args.warn_only else "FAIL: ") + m)
    if not failures:
        print("mutation thresholds met")
    return 0 if (args.warn_only or not failures) else 1


if __name__ == "__main__":
    sys.exit(main())
