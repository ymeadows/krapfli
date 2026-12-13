# SPDX-License-Identifier: MIT
"""Empirical study of which encoder parameters are honored at each quality level."""

from __future__ import annotations

import json
import random
import tempfile
from collections import defaultdict
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from pathlib import Path
from typing import Any, cast

from .manifest import FileEntry
from .refparams import (
    MAX_LGBLOCK,
    MAX_LGWIN,
    MIN_LGBLOCK,
    MIN_LGWIN,
    Config,
    valid_ndirect,
)
from .refrun import CandResult, run_refenc, set_concurrency


def dimension_variants(base: Config, n: int) -> dict[str, list[tuple[str, Config]]]:
    """One-at-a-time variants of ``base`` for every public parameter."""
    d: dict[str, list[tuple[str, Config]]] = {}
    d["lgwin"] = [(str(w), replace(base, lgwin=w)) for w in range(MIN_LGWIN, MAX_LGWIN + 1)]
    d["lgblock"] = [("default", replace(base, lgblock=0))] + [
        (str(b), replace(base, lgblock=b)) for b in range(MIN_LGBLOCK, MAX_LGBLOCK + 1)
    ]
    d["mode"] = [(m, replace(base, mode=i)) for i, m in enumerate(("generic", "text", "font"))]
    d["size_hint"] = [
        ("unset", replace(base, size_hint=0)),
        ("1", replace(base, size_hint=1)),
        ("1048575", replace(base, size_hint=(1 << 20) - 1)),
        ("1048576", replace(base, size_hint=1 << 20)),
        ("n", replace(base, size_hint=max(n, 1))),
        ("2^30", replace(base, size_hint=1 << 30)),
    ]
    d["literal_context_modeling"] = [
        ("enabled", replace(base, disable_lcm=False)),
        ("disabled", replace(base, disable_lcm=True)),
    ]
    pairs: list[tuple[str, Config]] = []
    for npf in range(4):
        for nd in valid_ndirect(npf):
            pairs.append((f"npostfix={npf},ndirect={nd}", replace(base, npostfix=npf, ndirect=nd)))
    d["npostfix_ndirect"] = pairs
    return d


def run_study(
    files: list[tuple[FileEntry, Path]],
    refenc: Path,
    qualities: list[int],
    jobs: int,
    log: Callable[[str], None] = print,
) -> dict[str, object]:
    set_concurrency(jobs)
    rows: list[dict[str, object]] = []
    with (
        tempfile.TemporaryDirectory(prefix="krapfli-study-") as td,
        ThreadPoolExecutor(max_workers=jobs * 2) as pool,
    ):
        work = Path(td)
        for q in qualities:
            for entry, path in files:
                n = entry.size
                base = Config(quality=q, lgwin=22)
                variants = dimension_variants(base, n)
                tasks: list[tuple[str, str, Config]] = [("base", "base", base)]
                for dim, vs in variants.items():
                    for label, cfg in vs:
                        tasks.append((dim, label, cfg))

                def one(t: tuple[str, str, Config], p: Path = path, n: int = n) -> CandResult:
                    return run_refenc(refenc, t[2], p, n, work)

                results: list[CandResult] = list(pool.map(one, tasks))
                base_res = results[0]
                for (dim, label, cfg), res in zip(tasks, results, strict=True):
                    rows.append(
                        {
                            "quality": q,
                            "file": entry.id,
                            "category": entry.category,
                            "bytes": n,
                            "dim": dim,
                            "value": label,
                            "config": cfg.label(),
                            "ok": res.ok,
                            "size": res.size,
                            "sha": res.sha256,
                            "same_as_base": res.ok and res.sha256 == base_res.sha256,
                            "delta": res.size - base_res.size,
                            "error": res.error,
                        }
                    )
                log(f"q{q} {entry.id} done")
    return {"qualities": qualities, "rows": rows}


def summarize(study: dict[str, object]) -> str:
    """Markdown summary: per quality and dimension, how often output differs from base."""
    rows = cast("list[dict[str, Any]]", study["rows"])
    agg: dict[tuple[int, str], dict[str, float]] = defaultdict(
        lambda: {"n": 0, "diff": 0, "better": 0, "worse": 0, "files_better": 0}
    )
    best_by_file: dict[tuple[int, str, str], int] = {}
    for r in rows:
        if r["dim"] == "base" or not r["ok"]:
            continue
        key = (int(r["quality"]), str(r["dim"]))
        a = agg[key]
        a["n"] += 1
        if not r["same_as_base"]:
            a["diff"] += 1
            if r["delta"] < 0:
                a["better"] += 1
            elif r["delta"] > 0:
                a["worse"] += 1
        fk = (int(r["quality"]), str(r["dim"]), str(r["file"]))
        best_by_file[fk] = min(best_by_file.get(fk, 0), int(r["delta"]))
    for (q, dim, _f), best in best_by_file.items():
        if best < 0:
            agg[(q, dim)]["files_better"] += 1
    lines = [
        "| quality | parameter | variants tried | output differs from base | smaller than base "
        "| larger than base | files with any gain |",
        "|---:|---|---:|---:|---:|---:|---:|",
    ]
    for (q, dim), a in sorted(agg.items()):
        lines.append(
            f"| {q} | {dim} | {int(a['n'])} | {int(a['diff'])} | {int(a['better'])} "
            f"| {int(a['worse'])} | {int(a['files_better'])} |"
        )
    return "\n".join(lines)


def save(study: dict[str, object], path: Path) -> None:
    path.write_text(json.dumps(study, indent=1), encoding="utf-8")


def _random_config(rng: random.Random) -> Config:
    q = rng.randint(0, 11)
    npf = rng.randint(0, 3)
    return Config(
        quality=q,
        lgwin=rng.randint(MIN_LGWIN, MAX_LGWIN),
        lgblock=rng.choice([0, *range(MIN_LGBLOCK, MAX_LGBLOCK + 1)]),
        mode=rng.randint(0, 2),
        size_hint=rng.choice([0, 1, 5000, (1 << 20) - 1, 1 << 20, 3 << 20, 1 << 30]),
        disable_lcm=rng.random() < 0.5,
        npostfix=npf,
        ndirect=rng.choice(valid_ndirect(npf)),
    )


def check_canonical(
    files: list[tuple[FileEntry, Path]],
    refenc: Path,
    per_file: int,
    jobs: int,
    seed: int = 20260101,
    log: Callable[[str], None] = print,
) -> dict[str, object]:
    """Empirically verify that ``canonical(cfg)`` yields byte-identical output to ``cfg``."""
    from .search import canonical  # noqa: PLC0415

    set_concurrency(jobs)
    rng = random.Random(seed)
    checked = 0
    mismatches: list[dict[str, object]] = []
    by_rule: dict[str, int] = defaultdict(int)
    with (
        tempfile.TemporaryDirectory(prefix="krapfli-canon-") as td,
        ThreadPoolExecutor(max_workers=jobs * 2) as pool,
    ):
        work = Path(td)
        for entry, path in files:
            n = entry.size
            cfgs = [_random_config(rng) for _ in range(per_file)]
            pairs = [(c, canonical(c, n)) for c in cfgs]
            flat = [c for p in pairs for c in p]

            def one(c: Config, p: Path = path, n: int = n) -> CandResult:
                return run_refenc(refenc, c, p, n, work)

            res = list(pool.map(one, flat))
            for i, (orig, canon) in enumerate(pairs):
                a, b = res[2 * i], res[2 * i + 1]
                checked += 1
                if orig != canon:
                    by_rule["rewritten"] += 1
                if not (a.ok and b.ok) or a.sha256 != b.sha256:
                    mismatches.append(
                        {
                            "file": entry.id,
                            "config": orig.label(),
                            "canonical": canon.label(),
                            "ok": [a.ok, b.ok],
                        }
                    )
            log(f"canonical check {entry.id}: {len(mismatches)} mismatches so far")
    return {
        "seed": seed,
        "checked": checked,
        "rewritten": by_rule["rewritten"],
        "mismatches": mismatches,
    }


DIMS = ("quality", "lgwin", "lgblock", "mode", "size_hint", "lcm", "distance")


def _differs_in(a: Config, b: Config) -> set[str]:
    out: set[str] = set()
    if a.quality != b.quality:
        out.add("quality")
    if a.lgwin != b.lgwin:
        out.add("lgwin")
    if a.lgblock != b.lgblock:
        out.add("lgblock")
    if a.mode != b.mode:
        out.add("mode")
    if a.size_hint != b.size_hint:
        out.add("size_hint")
    if a.disable_lcm != b.disable_lcm:
        out.add("lcm")
    if (a.npostfix, a.ndirect) != (b.npostfix, b.ndirect):
        out.add("distance")
    return out


def attribution(
    entries: list[FileEntry], candidates_dir: Path, refenc_sha8: str
) -> dict[str, dict[str, float]]:
    """How much each parameter contributes, from the cached search candidates.

    For each file, the stock configuration (``q11 lgwin22``) is compared with the best
    candidate that differs from it in exactly one parameter, and with the best candidate
    overall. Returns per-dimension totals over ``entries``.
    """
    from .search import canonical  # noqa: PLC0415

    totals: dict[str, dict[str, float]] = {d: {"bytes": 0, "files": 0} for d in DIMS}
    totals["all"] = {"bytes": 0, "files": 0}
    totals["stock"] = {"bytes": 0, "files": 0}
    for e in entries:
        path = candidates_dir / f"{e.sha256[:32]}-{refenc_sha8}.json"
        if not path.exists():
            continue
        raw = cast("dict[str, dict[str, Any]]", json.loads(path.read_text(encoding="utf-8")))
        cands = [(Config.from_label(k), int(v["size"])) for k, v in raw.items()]
        stock = canonical(Config(), e.size)
        stock_size = next((s for c, s in cands if c == stock), None)
        if stock_size is None:
            continue
        totals["stock"]["bytes"] += stock_size
        totals["all"]["bytes"] += min(s for _, s in cands)
        totals["all"]["files"] += 1 if min(s for _, s in cands) < stock_size else 0
        for d in DIMS:
            best = min(
                (s for c, s in cands if _differs_in(c, stock) == {d}),
                default=stock_size,
            )
            best = min(best, stock_size)
            totals[d]["bytes"] += best
            totals[d]["files"] += 1 if best < stock_size else 0
    return totals
