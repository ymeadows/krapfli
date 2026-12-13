# SPDX-License-Identifier: MIT
"""``ref-best``: parameter search over the unmodified reference encoder via refenc."""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import threading
from collections.abc import Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import cast

from .corpus import sha256_file
from .decoder import decode_argv
from .encoders import SEARCH_ALGORITHM_VERSION, CompressJob, CompressOutcome
from .measure import run_measured, tmp_path
from .paths import cache_dir, ref_brotli, ref_refenc
from .refparams import Config
from .refrun import CandResult, run_refenc
from .search import SearchOutcome, run_search

_cache_lock = threading.Lock()


def _candidate_cache_path(file_sha: str, refenc_sha: str) -> Path:
    return cache_dir() / "candidates" / f"{file_sha[:32]}-{refenc_sha[:8]}.json"


def _load_candidates(path: Path) -> dict[str, dict[str, object]]:
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    return cast("dict[str, dict[str, object]]", raw) if isinstance(raw, dict) else {}


def _save_candidates(path: Path, new: dict[str, dict[str, object]]) -> None:
    with _cache_lock:
        merged = _load_candidates(path)
        merged.update(new)
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp = path.with_name(path.name + f".{os.getpid()}.{threading.get_ident()}.tmp")
        tmp.write_text(json.dumps(merged), encoding="utf-8")
        tmp.replace(path)


@dataclass
class _Kept:
    lock: threading.Lock = field(default_factory=threading.Lock)
    best: CandResult | None = None

    def offer(self, res: CandResult) -> None:
        """Keep only the smallest successful output file seen so far."""
        with self.lock:
            if res.ok and res.out_path is not None:
                if self.best is None or res.size < self.best.size:
                    if self.best is not None and self.best.out_path is not None:
                        self.best.out_path.unlink(missing_ok=True)
                    self.best = res
                    return
            if res.out_path is not None:
                res.out_path.unlink(missing_ok=True)


def quick_verify(compressed: Path, src_sha: str, src_size: int, work: Path) -> bool:
    out = tmp_path(work, ".vfy")
    try:
        st = run_measured(decode_argv(ref_brotli(), compressed, out), timeout_s=900)
        return st.ok and out.stat().st_size == src_size and sha256_file(out) == src_sha
    finally:
        out.unlink(missing_ok=True)


@dataclass(frozen=True)
class SearchEncoder:
    name: str
    grid: str
    max_search_bytes: int = 0
    description: str = ""

    def __post_init__(self) -> None:
        if not self.description:
            object.__setattr__(
                self,
                "description",
                f"Best-of-many parameter search ({self.grid} grid) over the unmodified "
                "Google Brotli v1.2.1 encoder via refenc, round-trip verified",
            )

    def version(self) -> str:
        h = hashlib.sha256()
        h.update(f"{self.grid}|{SEARCH_ALGORITHM_VERSION}".encode())
        h.update(sha256_file(ref_refenc()).encode())
        return h.hexdigest()[:16]

    def compress(self, job: CompressJob) -> CompressOutcome:
        n = job.entry.size
        if self.max_search_bytes and n > self.max_search_bytes:
            return CompressOutcome(
                False, skipped=True, error=f"skipped: {n} bytes exceeds search limit"
            )
        refenc = ref_refenc()
        refenc_sha = sha256_file(refenc)
        cache_path = _candidate_cache_path(job.entry.sha256, refenc_sha)
        cached = _load_candidates(cache_path)
        fresh: dict[str, dict[str, object]] = {}
        fresh_lock = threading.Lock()
        kept = _Kept()
        cache_hits = 0
        hits_lock = threading.Lock()

        def one(cfg: Config) -> CandResult:
            nonlocal cache_hits
            ent = cached.get(cfg.label())
            if ent is not None:
                with hits_lock:
                    cache_hits += 1
                return CandResult(
                    cfg,
                    True,
                    int(str(ent["size"])),
                    str(ent["sha"]),
                    float(str(ent["wall"])),
                    float(str(ent["cpu"])),
                    int(str(ent["rss"])),
                )
            res = run_refenc(refenc, cfg, job.src, n, job.work_dir, keep_output=True)
            if res.ok:
                with fresh_lock:
                    fresh[cfg.label()] = {
                        "size": res.size,
                        "sha": res.sha256,
                        "wall": res.wall_s,
                        "cpu": res.cpu_s,
                        "rss": res.max_rss_bytes,
                    }
            kept.offer(res)
            return CandResult(
                res.config,
                res.ok,
                res.size,
                res.sha256,
                res.wall_s,
                res.cpu_s,
                res.max_rss_bytes,
                res.error,
            )

        def evaluate(configs: Sequence[Config]) -> list[CandResult]:
            return list(job.inner.map(one, configs))

        outcome = run_search(n, self.grid, evaluate)
        if fresh:
            _save_candidates(cache_path, fresh)
        return self._finish(job, outcome, kept, cache_hits, refenc)

    def _finish(
        self,
        job: CompressJob,
        outcome: SearchOutcome,
        kept: _Kept,
        cache_hits: int,
        refenc: Path,
    ) -> CompressOutcome:
        n = job.entry.size
        # Candidates in ascending size order; the first that round-trips wins.
        ordered = sorted((r for r in outcome.results if r.ok), key=lambda r: (r.size, r.config))
        rejected: list[str] = []
        winner: CandResult | None = None
        for cand in ordered:
            if kept.best is not None and kept.best.config == cand.config and kept.best.out_path:
                path = kept.best.out_path
                regenerated = False
            else:
                res = run_refenc(refenc, cand.config, job.src, n, job.work_dir, keep_output=True)
                if not res.ok or res.out_path is None or res.sha256 != cand.sha256:
                    rejected.append(f"{cand.config.label()}: nondeterministic or failed rerun")
                    continue
                path = res.out_path
                regenerated = True
            if quick_verify(path, job.entry.sha256, n, job.work_dir):
                winner = cand
                job.out.unlink(missing_ok=True)
                shutil.move(str(path), str(job.out))
                if kept.best is not None and kept.best.out_path and not regenerated:
                    kept.best = None
                break
            rejected.append(f"{cand.config.label()}: round trip failed")
            path.unlink(missing_ok=True)
            if not regenerated:
                kept.best = None
        if kept.best is not None and kept.best.out_path is not None:
            kept.best.out_path.unlink(missing_ok=True)
        if winner is None:
            return CompressOutcome(
                False, error="no candidate round-tripped: " + "; ".join(rejected)
            )
        top = [{"config": r.config.label(), "size": r.size} for r in ordered[:5]]
        extra: dict[str, object] = {
            "search": {
                "grid": self.grid,
                "configs_evaluated": outcome.evaluated,
                "configs_from_candidate_cache": cache_hits,
                "unique_outputs": outcome.unique_outputs,
                "duplicate_outputs": outcome.duplicate_outputs,
                "total_candidate_wall_s": round(outcome.total_wall_s, 3),
                "total_candidate_cpu_s": round(outcome.total_cpu_s, 3),
                "stages": outcome.stages,
                "best": winner.config.to_json(),
                "best_label": winner.config.label(),
                "top5": top,
                "rejected": rejected,
            }
        }
        return CompressOutcome(
            True,
            compressed_bytes=winner.size,
            wall_s=winner.wall_s,
            cpu_s=winner.cpu_s,
            max_rss_bytes=winner.max_rss_bytes,
            extra=extra,
        )
