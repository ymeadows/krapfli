# SPDX-License-Identifier: MIT
"""Markdown report generation from benchmark result files."""

from __future__ import annotations

import json
import statistics
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from ._types import search_info

Record = dict[str, Any]


def improvement_pct(baseline: int, new: int) -> float:
    """Percent smaller than baseline (positive means the new output is smaller)."""
    if baseline <= 0:
        return 0.0
    return (baseline - new) / baseline * 100.0


@dataclass(frozen=True)
class Comparison:
    files: int
    baseline_bytes: int
    new_bytes: int
    aggregate_pct: float
    mean_pct: float
    median_pct: float
    worst_pct: float
    worst_file: str
    best_pct: float
    best_file: str
    improved: int
    equal: int
    worse: int

    @property
    def improved_share(self) -> float:
        return self.improved / self.files * 100.0 if self.files else 0.0


def compare(pairs: list[tuple[str, int, int]]) -> Comparison | None:
    """``pairs`` is (file, baseline_bytes, new_bytes)."""
    if not pairs:
        return None
    pcts = [(improvement_pct(b, n), f) for f, b, n in pairs]
    base_total = sum(b for _, b, _ in pairs)
    new_total = sum(n for _, _, n in pairs)
    values = [p for p, _ in pcts]
    worst = min(pcts)
    best = max(pcts)
    return Comparison(
        files=len(pairs),
        baseline_bytes=base_total,
        new_bytes=new_total,
        aggregate_pct=improvement_pct(base_total, new_total),
        mean_pct=statistics.fmean(values),
        median_pct=statistics.median(values),
        worst_pct=worst[0],
        worst_file=worst[1],
        best_pct=best[0],
        best_file=best[1],
        improved=sum(1 for _, b, n in pairs if n < b),
        equal=sum(1 for _, b, n in pairs if n == b),
        worse=sum(1 for _, b, n in pairs if n > b),
    )


def load_records(paths: list[Path]) -> tuple[list[Record], dict[str, Any]]:
    """Merge records from several result files (later files win per file/encoder)."""
    merged: dict[tuple[str, str], Record] = {}
    meta: dict[str, Any] = {"encoders": {}, "names": [], "machine": {}, "decoder": {}, "jobs": []}
    for p in paths:
        doc = json.loads(p.read_text(encoding="utf-8"))
        meta["names"].append(doc.get("name", p.stem))
        meta["encoders"].update(doc.get("encoders", {}))
        meta["machine"] = doc.get("machine", meta["machine"])
        meta["decoder"] = doc.get("decoder", meta["decoder"])
        meta["jobs"].append(doc.get("jobs"))
        meta.setdefault("created", doc.get("created"))
        meta.setdefault("split", doc.get("split"))
        for r in doc["records"]:
            merged[(r["file"], r["encoder"])] = r
    return list(merged.values()), meta


def _fmt_bytes(n: float) -> str:
    return f"{int(n):,}"


def _fmt_pct(x: float) -> str:
    return f"{x:+.3f}%"


def _fmt_s(x: float) -> str:
    return f"{x:.3f}" if x < 100 else f"{x:.1f}"


def _fmt_mb(n: float) -> str:
    return f"{n / (1 << 20):.1f}"


def _ok(r: Record) -> bool:
    return bool(r.get("ok")) and bool(r.get("roundtrip_ok"))


def _table(header: list[str], rows: list[list[str]], align: list[str] | None = None) -> str:
    al = align or ["---"] * len(header)
    lines = ["| " + " | ".join(header) + " |", "|" + "|".join(al) + "|"]
    lines += ["| " + " | ".join(r) + " |" for r in rows]
    return "\n".join(lines)


def render(records: list[Record], meta: dict[str, Any], baseline: str, title: str = "") -> str:
    by_enc: dict[str, dict[str, Record]] = defaultdict(dict)
    for r in records:
        by_enc[r["encoder"]][r["file"]] = r
    encoders = list(by_enc)
    if baseline not in by_enc:
        raise SystemExit(f"baseline encoder {baseline!r} not in results; have {sorted(by_enc)}")
    # Put the baseline first, then the rest in a stable order.
    order = list(meta.get("encoders", {}))
    rank = {e: i for i, e in enumerate(order)}
    encoders = [
        baseline,
        *sorted((e for e in encoders if e != baseline), key=lambda e: (rank.get(e, 1 << 30), e)),
    ]
    base_recs = by_enc[baseline]
    info: dict[str, Record] = {}
    for r in records:
        info[r["file"]] = r

    out: list[str] = []
    out.append(f"# {title or 'Benchmark report'}")
    out.append("")
    out.append(f"- Result sets: {', '.join(str(n) for n in meta['names'])}")
    out.append(f"- Split: {meta.get('split')}; created: {meta.get('created')}")
    mach = meta.get("machine", {})
    out.append(
        f"- Machine: {mach.get('platform', '?')} "
        f"({mach.get('cpu_model', mach.get('machine', '?'))},"
        f" {mach.get('cpu_count', '?')} cores); jobs: {meta['jobs']}"
    )
    dec = meta.get("decoder", {})
    out.append(
        f"- Decoder: {dec.get('version', '?')} (sha256 {str(dec.get('sha256', ''))[:12]}...)"
    )
    out.append(
        f"- Baseline: `{baseline}`. Improvement is percent smaller than the baseline;"
        " positive is better, negative is worse."
    )
    out.append("")
    out.append("## Encoders")
    out.append("")
    out.append(
        _table(
            ["encoder", "version", "description"],
            [
                [
                    f"`{e}`",
                    f"`{meta['encoders'].get(e, {}).get('version', '')}`",
                    str(meta["encoders"].get(e, {}).get("description", "")),
                ]
                for e in encoders
            ],
        )
    )
    out.append("")

    # Aggregate table
    out.append("## Aggregate results")
    out.append("")
    out.append(
        "Comparison covers only files where both the encoder and the baseline succeeded and "
        "round-tripped. Files that failed or were skipped are counted in the "
        "`failed/skipped` column."
    )
    out.append("")
    rows: list[list[str]] = []
    for e in encoders:
        recs = by_enc[e]
        good = {f: r for f, r in recs.items() if _ok(r)}
        pairs = [
            (f, int(base_recs[f]["compressed_bytes"]), int(r["compressed_bytes"]))
            for f, r in good.items()
            if f in base_recs and _ok(base_recs[f])
        ]
        c = compare(pairs)
        if c is None:
            rows.append([f"`{e}`", "0", str(len(recs)), "", "", "", "", "", "", "", ""])
            continue
        failed = len(recs) - len(good)
        rows.append(
            [
                f"`{e}`",
                str(c.files),
                str(failed),
                _fmt_bytes(sum(int(info[f]["original_bytes"]) for f, _, _ in pairs)),
                _fmt_bytes(c.baseline_bytes),
                _fmt_bytes(c.new_bytes),
                _fmt_pct(c.aggregate_pct),
                _fmt_pct(c.mean_pct),
                _fmt_pct(c.median_pct),
                f"{_fmt_pct(c.worst_pct)} ({c.worst_file})",
                f"{c.improved_share:.1f}% ({c.improved}/{c.files}; "
                f"{c.equal} equal, {c.worse} worse)",
            ]
        )
    out.append(
        _table(
            [
                "encoder",
                "files",
                "failed/skipped",
                "original bytes",
                "baseline bytes",
                "encoder bytes",
                "aggregate gain",
                "mean gain",
                "median gain",
                "worst case",
                "files improved",
            ],
            rows,
        )
    )
    out.append("")

    # Timing and memory
    out.append("## Timing and memory")
    out.append("")
    out.append(
        "Times are sums over the files compared above (each file measured once, possibly while "
        "other jobs ran concurrently). For `ref-best*` encoders the compress columns describe "
        "the winning configuration only; the search column is the total CPU spent over all "
        "candidate configurations. Decompression uses the unmodified reference decoder; MB/s is "
        "original bytes divided by the best of up to 5 runs of wall time (includes process "
        "start-up, so tiny files are dominated by it)."
    )
    out.append("")
    trows: list[list[str]] = []
    for e in encoders:
        good = {f: r for f, r in by_enc[e].items() if _ok(r)}
        if not good:
            continue
        orig = sum(int(r["original_bytes"]) for r in good.values())
        wall = sum(float(r["compress_wall_s"]) for r in good.values())
        cpu = sum(float(r["compress_cpu_s"]) for r in good.values())
        rss = max(int(r["compress_max_rss_bytes"]) for r in good.values())
        dwall = sum(float(r["decompress_best_wall_s"]) for r in good.values())
        drss = max(int(r["decompress_max_rss_bytes"]) for r in good.values())
        search_cpu = sum(
            float(search_info(r).get("total_candidate_cpu_s", 0.0)) for r in good.values()
        )
        cand = sum(int(search_info(r).get("configs_evaluated", 0)) for r in good.values())
        trows.append(
            [
                f"`{e}`",
                _fmt_s(wall),
                _fmt_s(cpu),
                _fmt_s(search_cpu) if search_cpu else "-",
                str(cand) if cand else "-",
                f"{orig / 1e6 / wall:.2f}" if wall else "-",
                _fmt_mb(rss),
                f"{orig / 1e6 / dwall:.1f}" if dwall else "-",
                _fmt_mb(drss),
            ]
        )
    out.append(
        _table(
            [
                "encoder",
                "compress wall s",
                "compress CPU s",
                "search CPU s",
                "configs run",
                "compress MB/s",
                "compress peak RSS MiB",
                "decompress MB/s",
                "decompress peak RSS MiB",
            ],
            trows,
        )
    )
    out.append("")

    # Per category
    cats = sorted({r["category"] for r in records})
    out.append("## Per-category results")
    out.append("")
    out.append(
        "Each cell is `aggregate gain over baseline (median per-file gain)`; "
        "the second table has bytes."
    )
    out.append("")
    other = encoders[1:]
    crow: list[list[str]] = []
    brow: list[list[str]] = []
    for cat in cats:
        files = [f for f, r in base_recs.items() if r["category"] == cat and _ok(r)]
        row = [cat, str(len(files))]
        brow_i = [cat, _fmt_bytes(sum(int(base_recs[f]["compressed_bytes"]) for f in files))]
        for e in other:
            pairs = [
                (f, int(base_recs[f]["compressed_bytes"]), int(by_enc[e][f]["compressed_bytes"]))
                for f in files
                if f in by_enc[e] and _ok(by_enc[e][f])
            ]
            c = compare(pairs)
            row.append(f"{_fmt_pct(c.aggregate_pct)} ({_fmt_pct(c.median_pct)})" if c else "-")
            brow_i.append(_fmt_bytes(c.new_bytes) if c else "-")
        crow.append(row)
        brow.append(brow_i)
    out.append(_table(["category", "files", *[f"`{e}`" for e in other]], crow))
    out.append("")
    out.append(_table(["category", f"`{baseline}` bytes", *[f"`{e}` bytes" for e in other]], brow))
    out.append("")

    # Per file
    out.append("## Per-file results")
    out.append("")
    out.append(
        "Bytes per encoder; for non-baseline encoders the gain over the baseline "
        "follows in parentheses."
    )
    out.append("")
    frows: list[list[str]] = []
    for f in sorted(base_recs, key=lambda f: (info[f]["category"], f)):
        br = base_recs[f]
        row = [f"`{f}`", info[f]["category"], _fmt_bytes(info[f]["original_bytes"])]
        row.append(_fmt_bytes(br["compressed_bytes"]) if _ok(br) else "FAIL")
        for e in other:
            cell = by_enc[e].get(f)
            if cell is None:
                row.append("-")
            elif not _ok(cell):
                row.append("skipped" if cell.get("skipped") else "FAIL")
            elif _ok(br):
                gain = improvement_pct(int(br["compressed_bytes"]), int(cell["compressed_bytes"]))
                row.append(f"{_fmt_bytes(cell['compressed_bytes'])} ({_fmt_pct(gain)})")
            else:
                row.append(_fmt_bytes(cell["compressed_bytes"]))
        frows.append(row)
    out.append(
        _table(["file", "category", "original", f"`{baseline}`", *[f"`{e}`" for e in other]], frows)
    )
    out.append("")

    # Failures
    bad = [r for r in records if not _ok(r) and not r.get("skipped")]
    if bad:
        out.append("## Failures")
        out.append("")
        for r in bad:
            out.append(f"- `{r['encoder']}` on `{r['file']}`: {r.get('error', '')}")
        out.append("")
    skipped = [r for r in records if r.get("skipped")]
    if skipped:
        out.append("## Skipped")
        out.append("")
        for r in skipped:
            out.append(f"- `{r['encoder']}` on `{r['file']}`: {r.get('error', '')}")
        out.append("")
    return "\n".join(out)


SECTION_KEYS = {
    "Encoders": "encoders",
    "Aggregate results": "aggregate",
    "Timing and memory": "timing",
    "Per-category results": "category",
    "Per-file results": "file",
    "Failures": "failures",
    "Skipped": "failures",
}


def select_sections(text: str, keep: set[str] | None, heading_offset: int = 0) -> str:
    """Keep only the named sections of a rendered report and optionally demote headings.

    ``keep`` holds keys from ``SECTION_KEYS`` plus ``header`` (the lines before the first
    ``##``); ``None`` keeps everything.
    """
    parts = text.split("\n## ")
    kept: list[str] = []
    for i, part in enumerate(parts):
        if i == 0:
            if keep is None or "header" in keep:
                kept.append(part)
            continue
        title = part.split("\n", 1)[0].strip()
        key = SECTION_KEYS.get(title, title)
        if keep is None or key in keep:
            kept.append("## " + part)
    out = "\n".join(kept)
    if heading_offset:
        prefix = "#" * heading_offset
        out = "\n".join(prefix + line if line.startswith("#") else line for line in out.split("\n"))
    return out
