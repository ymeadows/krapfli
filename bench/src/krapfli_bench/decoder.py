# SPDX-License-Identifier: MIT
"""Reference decoder wrapper: round-trip verification and decompression timing."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from .corpus import sha256_file
from .measure import RunStats, run_measured, tmp_path


@dataclass(frozen=True)
class DecodeResult:
    ok: bool  # decoder exited 0 and output equals the original byte for byte
    error: str
    best_wall_s: float
    best_cpu_s: float
    max_rss_bytes: int
    runs: int
    mbps: float  # decompressed MB (1e6 bytes) per second, from the best run

    @staticmethod
    def failed(error: str) -> DecodeResult:
        return DecodeResult(False, error, 0.0, 0.0, 0, 0, 0.0)


def decode_argv(decoder: Path, compressed: Path, out: Path) -> list[str]:
    return [str(decoder), "-d", "-f", "-o", str(out), str(compressed)]


def verify_and_time(
    decoder: Path,
    compressed: Path,
    original: Path,
    original_sha256: str,
    original_size: int,
    work_dir: Path,
    max_repeats: int = 5,
    time_budget_s: float = 1.0,
) -> DecodeResult:
    """Decode ``compressed`` with the unmodified reference decoder.

    The first run is always performed and verified. Further runs (up to ``max_repeats``
    total) happen only while the cumulative time stays below ``time_budget_s``, and the
    best wall time is reported to suppress scheduler noise.
    """
    del original  # identity is checked through the recorded sha256 and size
    out = tmp_path(work_dir, ".dec")
    try:
        stats: list[RunStats] = []
        total = 0.0
        while len(stats) < max_repeats:
            out.unlink(missing_ok=True)
            st = run_measured(decode_argv(decoder, compressed, out), timeout_s=600)
            stats.append(st)
            if not st.ok:
                return DecodeResult.failed(f"decoder exit {st.returncode}: {st.stderr.strip()}")
            total += st.wall_s
            if len(stats) == 1:
                if out.stat().st_size != original_size or sha256_file(out) != original_sha256:
                    return DecodeResult.failed("round trip mismatch")
            if total >= time_budget_s:
                break
        best = min(stats, key=lambda s: s.wall_s)
        mbps = (original_size / 1e6) / best.wall_s if best.wall_s > 0 else 0.0
        return DecodeResult(
            ok=True,
            error="",
            best_wall_s=best.wall_s,
            best_cpu_s=best.cpu_s,
            max_rss_bytes=max(s.max_rss_bytes for s in stats),
            runs=len(stats),
            mbps=mbps,
        )
    finally:
        out.unlink(missing_ok=True)
