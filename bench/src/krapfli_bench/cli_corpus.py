# SPDX-License-Identifier: MIT
"""``krapfli-bench corpus`` subcommands."""

from __future__ import annotations

import argparse
import sys
from collections import defaultdict

from . import corpus as corpus_mod
from . import corpus_doc
from . import manifest as manifest_mod
from ._types import SubParsers
from .paths import corpus_data_dir, manifest_path

SPLIT_CHOICES = ["dev", "heldout", "web", "all", "every"]


def add_parser(sub: SubParsers) -> None:
    p = sub.add_parser("corpus", help="fetch, pin, verify and summarize the benchmark corpus")
    cs = p.add_subparsers(dest="corpus_cmd", required=True)

    f = cs.add_parser("fetch", help="download files into corpus/data and verify checksums")
    f.add_argument("--include-large", action="store_true", help="also fetch files marked large")
    f.add_argument(
        "--split",
        choices=SPLIT_CHOICES,
        default="all",
        help="all = dev + heldout (the classic corpus); web must be requested by name; "
        "every = all three",
    )
    f.add_argument("--workers", type=int, default=6)

    pin = cs.add_parser("pin", help="download entries lacking a checksum and record sha256/size")
    pin.add_argument("--include-large", action="store_true")
    pin.add_argument("--workers", type=int, default=6)

    v = cs.add_parser("verify", help="verify checksums of files already on disk")
    v.add_argument("--include-large", action="store_true")
    v.add_argument("--split", choices=SPLIT_CHOICES, default="all")

    cs.add_parser("summary", help="print file counts and bytes per split and category")
    cs.add_parser("doc", help="regenerate corpus/README.md from the manifest")


def run(args: argparse.Namespace) -> int:
    man = manifest_mod.load(manifest_path())
    data_dir = corpus_data_dir()
    cmd: str = args.corpus_cmd
    if cmd == "summary":
        return _summary(man)
    if cmd == "doc":
        target = manifest_path().with_name("README.md")
        target.write_text(corpus_doc.render(man), encoding="utf-8")
        print(f"wrote {target}")
        return 0
    entries = man.select(split=getattr(args, "split", None), include_large=bool(args.include_large))
    if cmd == "pin":
        todo = [e for e in entries if not e.pinned]
        print(f"pinning {len(todo)} entries")
        results = corpus_mod.fetch_all(man, todo, data_dir, args.workers, pin=True)
        updated = {r.entry.id: r.entry for r in results if r.status == "pinned"}
        failed = [r for r in results if r.status not in ("pinned",)]
        new_entries = [updated.get(e.id, e) for e in man.entries]
        manifest_mod.save(man.with_entries(new_entries), manifest_path())
        print(f"pinned {len(updated)}; failed {len(failed)}")
        for r in failed:
            print(f"  FAILED {r.entry.id}: {r.status} {r.detail}")
        return 1 if failed else 0
    if cmd == "fetch":
        unpinned = [e for e in entries if not e.pinned]
        if unpinned:
            print(
                f"error: {len(unpinned)} entries lack checksums; run `corpus pin`", file=sys.stderr
            )
            return 2
        results = corpus_mod.fetch_all(man, entries, data_dir, args.workers)
        counts: dict[str, int] = defaultdict(int)
        for r in results:
            counts[r.status] += 1
        print("fetch: " + ", ".join(f"{k}={v}" for k, v in sorted(counts.items())))
        bad = [r for r in results if r.status in ("mismatch", "error")]
        return 1 if bad else 0
    if cmd == "verify":
        problems = corpus_mod.verify(entries, data_dir)
        for e, why in problems:
            print(f"BAD {e.id}: {why}")
        print(f"verified {len(entries) - len(problems)}/{len(entries)} files")
        return 1 if problems else 0
    return 2


def _summary(man: manifest_mod.Manifest) -> int:
    rows: dict[tuple[str, str], list[int]] = defaultdict(lambda: [0, 0])
    for e in man.entries:
        r = rows[(e.split, e.category)]
        r[0] += 1
        r[1] += max(e.size, 0)
    print(f"{'split':8} {'category':16} {'files':>6} {'bytes':>14}")
    tot: dict[str, list[int]] = defaultdict(lambda: [0, 0])
    for (split, cat), (n, b) in sorted(rows.items()):
        print(f"{split:8} {cat:16} {n:6d} {b:14d}")
        tot[split][0] += n
        tot[split][1] += b
    for split, (n, b) in sorted(tot.items()):
        print(f"{split:8} {'TOTAL':16} {n:6d} {b:14d}")
    return 0
