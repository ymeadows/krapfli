# SPDX-License-Identifier: MIT
"""Execute refenc for one configuration."""

from __future__ import annotations

import threading
from dataclasses import dataclass
from pathlib import Path

from .corpus import sha256_file
from .measure import run_measured, tmp_path
from .refparams import Config

# Global limit on concurrently running leaf processes (set by the runner).
_slots: threading.BoundedSemaphore | None = None
_slots_lock = threading.Lock()


def set_concurrency(jobs: int) -> None:
    global _slots
    with _slots_lock:
        _slots = threading.BoundedSemaphore(max(1, jobs))


def slot() -> threading.BoundedSemaphore:
    global _slots
    with _slots_lock:
        if _slots is None:
            _slots = threading.BoundedSemaphore(1)
        return _slots


@dataclass(frozen=True)
class CandResult:
    config: Config
    ok: bool
    size: int
    sha256: str
    wall_s: float
    cpu_s: float
    max_rss_bytes: int
    error: str = ""
    out_path: Path | None = None  # only set when keep_output=True


def run_refenc(
    refenc: Path,
    cfg: Config,
    src: Path,
    n: int,
    work_dir: Path,
    keep_output: bool = False,
    timeout_s: float = 3600,
) -> CandResult:
    out = tmp_path(work_dir, ".br")
    argv = [str(refenc), *cfg.args(n), str(src), str(out)]
    with slot():
        st = run_measured(argv, timeout_s=timeout_s)
    if not st.ok:
        out.unlink(missing_ok=True)
        return CandResult(
            cfg, False, 0, "", st.wall_s, st.cpu_s, st.max_rss_bytes, st.stderr.strip()
        )
    size = out.stat().st_size
    digest = sha256_file(out)
    if keep_output:
        return CandResult(cfg, True, size, digest, st.wall_s, st.cpu_s, st.max_rss_bytes, "", out)
    out.unlink(missing_ok=True)
    return CandResult(cfg, True, size, digest, st.wall_s, st.cpu_s, st.max_rss_bytes)
