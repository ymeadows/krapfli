# SPDX-License-Identifier: MIT
"""``krapfli-bench run`` and ``krapfli-bench report``."""

from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

from . import corpus as corpus_mod
from . import manifest as manifest_mod
from . import report as report_mod
from . import runner
from ._types import SubParsers
from .encoders import ensure_tools, resolve_encoders
from .paths import corpus_data_dir, manifest_path


def add_parsers(sub: SubParsers) -> None:
    r = sub.add_parser("run", help="run encoders over the corpus and record results")
    r.add_argument(
        "--encoders",
        nargs="+",
        required=True,
        help="built-in names (ref-q11, ref-q11-cli, ref-q11-w24, ref-best, ref-best-full), "
        "names from bench/encoders.toml, or cmd:[NAME=]TEMPLATE with {in} and {out}",
    )
    r.add_argument(
        "--split",
        choices=["dev", "heldout", "web", "all"],
        default="dev",
        help="all = dev + heldout; web is the large web-asset split",
    )
    r.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    r.add_argument(
        "--out", type=Path, required=True, help="results JSON path (CSV written beside it)"
    )
    r.add_argument(
        "--include-large", action="store_true", help="include files marked large (enwik8)"
    )
    r.add_argument(
        "--max-size", type=int, default=None, help="skip files larger than this many bytes"
    )
    r.add_argument("--categories", nargs="*", default=None)
    r.add_argument("--only", nargs="*", default=None, help="substrings of file ids to keep")
    r.add_argument("--no-cache", action="store_true", help="ignore and do not read cached results")
    r.add_argument(
        "--max-search-bytes",
        type=int,
        default=0,
        help="ref-best* skips files larger than this many bytes (0 = no limit)",
    )
    r.add_argument("--decode-repeats", type=int, default=5)
    r.add_argument("--encoder-file", type=Path, default=None)
    r.add_argument("--name", default=None, help="name stored in the results (default: file stem)")

    p = sub.add_parser("report", help="render a Markdown report from result files")
    p.add_argument("results", nargs="+", type=Path)
    p.add_argument("--baseline", default="ref-q11")
    p.add_argument("--out", type=Path, default=None, help="write here instead of stdout")
    p.add_argument("--title", default="")
    p.add_argument(
        "--sections",
        nargs="*",
        default=None,
        choices=["header", "encoders", "aggregate", "timing", "category", "file", "failures"],
        help="only include these sections (default: all)",
    )
    p.add_argument(
        "--heading-offset", type=int, default=0, help="demote Markdown headings by this many levels"
    )


def run(args: argparse.Namespace) -> int:
    ensure_tools()
    man = manifest_mod.load(manifest_path())
    entries = man.select(
        split=args.split,
        include_large=args.include_large,
        max_size=args.max_size,
        categories=args.categories,
    )
    if args.only:
        entries = [e for e in entries if any(s in e.id for s in args.only)]
    bad = corpus_mod.verify(entries, corpus_data_dir())
    if bad:
        print(
            f"error: {len(bad)} corpus files missing or corrupt; run `krapfli-bench corpus fetch`",
            file=sys.stderr,
        )
        for e, why in bad[:10]:
            print(f"  {e.id}: {why}", file=sys.stderr)
        return 2
    names: list[str] = []
    for tok in args.encoders:
        if tok.startswith("cmd:"):
            names.append(tok)
        else:
            names.extend(t for t in tok.split(",") if t)
    encs = resolve_encoders(names, args.encoder_file, args.max_search_bytes)
    opts = runner.RunOptions(
        jobs=args.jobs, use_cache=not args.no_cache, decode_repeats=args.decode_repeats
    )
    print(f"{len(entries)} files x {len(encs)} encoders, jobs={args.jobs}")
    records = runner.run_benchmark(entries, encs, opts)
    selection = {
        "split": args.split,
        "include_large": args.include_large,
        "max_size": args.max_size,
        "categories": args.categories,
        "only": args.only,
        "max_search_bytes": args.max_search_bytes,
        "files": len(entries),
    }
    doc = runner.build_result_doc(
        args.name or args.out.stem, records, encs, opts, args.split, selection
    )
    csv_path = runner.write_results(doc, args.out)
    failed = [r for r in records if not r.get("ok") and not r.get("skipped")]
    print(f"wrote {args.out} and {csv_path}; failures: {len(failed)}")
    for r in failed:
        print(f"  FAIL {r['encoder']} {r['file']}: {r.get('error')}")
    return 1 if failed else 0


def report(args: argparse.Namespace) -> int:
    records, meta = report_mod.load_records(list(args.results))
    text = report_mod.render(records, meta, args.baseline, args.title)
    text = report_mod.select_sections(
        text, set(args.sections) if args.sections else None, args.heading_offset
    )
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text + "\n", encoding="utf-8")
        print(f"wrote {args.out}")
    else:
        print(text)
    return 0
