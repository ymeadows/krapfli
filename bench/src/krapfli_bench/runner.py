# SPDX-License-Identifier: MIT
"""Benchmark runner: compress, decompress, verify, measure, cache."""

from __future__ import annotations

import contextlib
import csv
import json
import os
import platform
import shutil
import subprocess
import tempfile
import time
from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from . import cache as cache_mod
from . import decoder as decoder_mod
from ._types import search_info
from .corpus import sha256_file
from .encoders import CompressJob, CompressOutcome, Encoder
from .manifest import FileEntry
from .paths import corpus_data_dir, manifest_path, ref_brotli, ref_refenc
from .refrun import set_concurrency, slot

RESULT_SCHEMA = 1

CSV_FIELDS = [
    "file",
    "category",
    "split",
    "corpus",
    "encoder",
    "original_bytes",
    "compressed_bytes",
    "ratio",
    "compress_wall_s",
    "compress_cpu_s",
    "compress_max_rss_bytes",
    "decompress_mbps",
    "decompress_best_wall_s",
    "decompress_max_rss_bytes",
    "roundtrip_ok",
    "ok",
    "error",
    "from_cache",
    "search_candidates",
    "search_cpu_s",
    "best_config",
]


@dataclass(frozen=True)
class RunOptions:
    jobs: int
    use_cache: bool = True
    decode_repeats: int = 5
    keep_going: bool = True


def _hostname_info() -> dict[str, Any]:
    info: dict[str, Any] = {
        "platform": platform.platform(),
        "machine": platform.machine(),
        "python": platform.python_version(),
        "cpu_count": os.cpu_count(),
    }
    with contextlib.suppress(OSError):
        info["cpu_model"] = subprocess.run(
            ["/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"],
            capture_output=True,
            text=True,
            check=False,
        ).stdout.strip()
    return info


def decoder_info() -> dict[str, str]:
    dec = ref_brotli()
    ver = subprocess.run([str(dec), "--version"], capture_output=True, text=True, check=False)
    return {"path": str(dec), "sha256": sha256_file(dec), "version": ver.stdout.strip()}


def _record_base(entry: FileEntry, enc: Encoder, version: str) -> dict[str, Any]:
    return {
        "file": entry.id,
        "sha256": entry.sha256,
        "category": entry.category,
        "split": entry.split,
        "corpus": entry.corpus,
        "original_bytes": entry.size,
        "encoder": enc.name,
        "encoder_version": version,
    }


def run_one(
    entry: FileEntry,
    enc: Encoder,
    version: str,
    inner: ThreadPoolExecutor,
    opts: RunOptions,
    work_root: Path,
) -> dict[str, Any]:
    rec = _record_base(entry, enc, version)
    key = cache_mod.cache_key(entry.sha256, enc.name, version)
    if opts.use_cache:
        hit = cache_mod.load(key)
        if hit is not None:
            hit["from_cache"] = True
            return hit
    src = corpus_data_dir() / entry.id
    work = Path(tempfile.mkdtemp(prefix="job-", dir=work_root))
    try:
        out = work / "out.br"
        job = CompressJob(entry=entry, src=src, out=out, work_dir=work, inner=inner)
        try:
            outcome = enc.compress(job)
        except Exception as exc:
            outcome = CompressOutcome(False, error=f"{type(exc).__name__}: {exc}")
        rec["from_cache"] = False
        if outcome.skipped:
            rec.update(ok=False, skipped=True, error=outcome.error, roundtrip_ok=False)
            return rec
        rec.update(
            ok=outcome.ok,
            skipped=False,
            error=outcome.error,
            compressed_bytes=outcome.compressed_bytes,
            compress_wall_s=outcome.wall_s,
            compress_cpu_s=outcome.cpu_s,
            compress_max_rss_bytes=outcome.max_rss_bytes,
            extra=outcome.extra,
        )
        if not outcome.ok:
            rec["roundtrip_ok"] = False
            return rec
        with slot():
            dec = decoder_mod.verify_and_time(
                ref_brotli(),
                out,
                src,
                entry.sha256,
                entry.size,
                work,
                max_repeats=opts.decode_repeats,
            )
        rec.update(
            roundtrip_ok=dec.ok,
            decompress_mbps=dec.mbps,
            decompress_best_wall_s=dec.best_wall_s,
            decompress_best_cpu_s=dec.best_cpu_s,
            decompress_max_rss_bytes=dec.max_rss_bytes,
            decompress_runs=dec.runs,
        )
        if not dec.ok:
            rec["ok"] = False
            rec["error"] = f"round trip failed: {dec.error}"
        if rec["ok"]:
            cache_mod.store(key, rec)
        return rec
    finally:
        shutil.rmtree(work, ignore_errors=True)


def run_benchmark(
    entries: list[FileEntry],
    encoders: list[Encoder],
    opts: RunOptions,
    log: Callable[[str], None] = print,
) -> list[dict[str, Any]]:
    set_concurrency(opts.jobs)
    versions = {e.name: e.version() for e in encoders}
    tasks = [(en, enc) for en in sorted(entries, key=lambda e: -e.size) for enc in encoders]
    records: list[dict[str, Any]] = []
    t0 = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="krapfli-bench-") as td:
        work_root = Path(td)
        with (
            ThreadPoolExecutor(max_workers=opts.jobs) as inner,
            ThreadPoolExecutor(max_workers=opts.jobs) as outer,
        ):
            futs: list[tuple[FileEntry, Encoder, Future[dict[str, Any]]]] = [
                (
                    en,
                    enc,
                    outer.submit(run_one, en, enc, versions[enc.name], inner, opts, work_root),
                )
                for en, enc in tasks
            ]
            for done, (en, enc, fut) in enumerate(futs, 1):
                rec = fut.result()
                records.append(rec)
                status = "cached" if rec.get("from_cache") else ("ok" if rec.get("ok") else "FAIL")
                if rec.get("skipped"):
                    status = "skipped"
                size = rec.get("compressed_bytes", "-")
                log(
                    f"[{done}/{len(futs)} {time.monotonic() - t0:6.0f}s] {status:7} "
                    f"{enc.name:14} {en.id} {en.size} -> {size}"
                )
    records.sort(key=lambda r: (r["file"], r["encoder"]))
    return records


def build_result_doc(
    name: str,
    records: list[dict[str, Any]],
    encoders: list[Encoder],
    opts: RunOptions,
    split: str,
    selection: dict[str, Any],
) -> dict[str, Any]:
    return {
        "schema": RESULT_SCHEMA,
        "name": name,
        "created": datetime.now(UTC).isoformat(timespec="seconds"),
        "split": split,
        "selection": selection,
        "jobs": opts.jobs,
        "timing_note": (
            f"Compression and decompression were timed while up to {opts.jobs} jobs ran "
            "concurrently on the same machine; CPU time is less sensitive to contention "
            "than wall time. Cached records keep the timings of the run that produced them."
        ),
        "machine": _hostname_info(),
        "decoder": decoder_info(),
        "refenc_sha256": sha256_file(ref_refenc()),
        "manifest_sha256": sha256_file(manifest_path()),
        "encoders": {
            e.name: {"version": e.version(), "description": e.description} for e in encoders
        },
        "records": records,
    }


def write_results(doc: dict[str, Any], out: Path) -> Path:
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(doc, indent=1) + "\n", encoding="utf-8")
    csv_path = out.with_suffix(".csv")
    with csv_path.open("w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=CSV_FIELDS)
        w.writeheader()
        for r in doc["records"]:
            orig = r["original_bytes"]
            comp = r.get("compressed_bytes")
            search = search_info(r)
            w.writerow(
                {
                    "file": r["file"],
                    "category": r["category"],
                    "split": r["split"],
                    "corpus": r["corpus"],
                    "encoder": r["encoder"],
                    "original_bytes": orig,
                    "compressed_bytes": comp if comp is not None else "",
                    "ratio": f"{comp / orig:.6f}" if comp is not None and orig else "",
                    "compress_wall_s": r.get("compress_wall_s", ""),
                    "compress_cpu_s": r.get("compress_cpu_s", ""),
                    "compress_max_rss_bytes": r.get("compress_max_rss_bytes", ""),
                    "decompress_mbps": r.get("decompress_mbps", ""),
                    "decompress_best_wall_s": r.get("decompress_best_wall_s", ""),
                    "decompress_max_rss_bytes": r.get("decompress_max_rss_bytes", ""),
                    "roundtrip_ok": r.get("roundtrip_ok", ""),
                    "ok": r.get("ok", ""),
                    "error": r.get("error", ""),
                    "from_cache": r.get("from_cache", ""),
                    "search_candidates": search.get("configs_evaluated", ""),
                    "search_cpu_s": search.get("total_candidate_cpu_s", ""),
                    "best_config": search.get("best_label", ""),
                }
            )
    return csv_path
