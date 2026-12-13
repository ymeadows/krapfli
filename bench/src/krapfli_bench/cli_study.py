# SPDX-License-Identifier: MIT
"""``krapfli-bench params-study``: which encoder parameters are honored."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path

from . import manifest as manifest_mod
from . import study
from ._types import SubParsers
from .corpus import sha256_file
from .paths import bench_dir, cache_dir, corpus_data_dir, manifest_path, ref_refenc

DEFAULT_SAMPLE = [
    "synthetic/small-text-2k",
    "canterbury/cp.html",
    "canterbury/alice29.txt",
    "canterbury/kennedy.xls",
    "calgary/paper1",
    "calgary/obj2",
    "web/js/jquery-3.7.1.js",
    "web/js/lodash-4.17.21.min.js",
    "web/css/bootstrap-5.3.2.css",
    "web/json/vega-cars.json",
    "web/html/rfc7932-brotli.html",
    "web/svg/ghostscript-tiger.svg",
    "web/wasm/sql-wasm-1.10.2.wasm",
    "web/font/fa-solid-900-6.5.1.ttf",
    "web/xml/cldr-en-44.xml",
    "canterbury-large/E.coli",
    "silesia/xml",
]


def add_parser(sub: SubParsers) -> None:
    p = sub.add_parser(
        "params-study", help="measure which refenc parameters change the output at each quality"
    )
    p.add_argument(
        "--files", nargs="*", default=None, help="manifest ids (default: built-in sample)"
    )
    p.add_argument("--qualities", type=int, nargs="*", default=[11, 10, 9, 7, 5, 2])
    p.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 1))
    p.add_argument("--out", type=Path, default=bench_dir() / "results" / "params-study.json")
    p.add_argument("--markdown", type=Path, default=bench_dir() / "reports" / "params-study.md")
    p.add_argument(
        "--attribution",
        action="store_true",
        help="summarize per-parameter gains from the cached ref-best search candidates",
    )
    p.add_argument(
        "--check-canonical",
        type=int,
        default=0,
        metavar="N",
        help="instead of the study, verify the search's equivalence rules on N random configs "
        "per file (writes bench/results/canonical-check.json)",
    )


def run(args: argparse.Namespace) -> int:
    man = manifest_mod.load(manifest_path())
    by_id = {e.id: e for e in man.entries}
    ids: list[str] = args.files or DEFAULT_SAMPLE
    files = [(by_id[i], corpus_data_dir() / i) for i in ids]
    if args.attribution:
        return _attribution(man)
    if args.check_canonical:
        res = study.check_canonical(files, ref_refenc(), args.check_canonical, args.jobs)
        out = bench_dir() / "results" / "canonical-check.json"
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(res, indent=1), encoding="utf-8")
        print(
            f"checked {res['checked']} configs ({res['rewritten']} rewritten by canonical); "
            f"mismatches: {len(res['mismatches'])}"  # type: ignore[arg-type]
        )
        return 1 if res["mismatches"] else 0
    data = study.run_study(files, ref_refenc(), list(args.qualities), args.jobs)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    study.save(data, args.out)
    md = study.summarize(data)
    args.markdown.parent.mkdir(parents=True, exist_ok=True)
    args.markdown.write_text(
        f"# Parameter study (generated)\n\nFiles: {', '.join(ids)}\n\n{md}\n",
        encoding="utf-8",
    )
    print(md)
    return 0


def _attribution(man: manifest_mod.Manifest) -> int:
    refenc_sha8 = sha256_file(ref_refenc())[:8]
    cdir = cache_dir() / "candidates"
    print("| split | files | stock bytes | " + " | ".join(study.DIMS) + " | all |")
    print("|---|---:|---:|" + "---:|" * (len(study.DIMS) + 1))
    for split in ("dev", "heldout"):
        entries = man.select(split=split, include_large=False)
        t = study.attribution(entries, cdir, refenc_sha8)
        stock = int(t["stock"]["bytes"])
        cells: list[str] = []
        for d in (*study.DIMS, "all"):
            saved = stock - int(t[d]["bytes"])
            cells.append(f"{saved:,} ({saved / stock * 100:.3f}%, {int(t[d]['files'])} files)")
        print(f"| {split} | {len(entries)} | {stock:,} | " + " | ".join(cells) + " |")
    return 0
